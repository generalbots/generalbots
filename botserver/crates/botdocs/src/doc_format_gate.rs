//! #3269 — one gate between a Drive object and the DOCX parser.
//!
//! `docx_rs::read_docx` (and the patch/write-back path) only understands OOXML
//! packages: a ZIP with `[Content_Types].xml` and `word/document.xml`. Every
//! other byte stream a `.docx`-shaped key can hold — legacy OLE2 `.doc`, ODF
//! `.odt`, `.rtf`, an unrelated ZIP — used to be handed to that parser and came
//! back as an opaque converter error (or, on save, a corrupt replacement).
//!
//! The gate never trusts the extension: it looks at the bytes. The extension is
//! only used to name a format when the bytes are not recognisable, so the
//! refusal still tells the user what the file claims to be. A refusal is
//! rendered as a stable machine code plus the target object, so the editor can
//! say "this is an ODT" instead of "the app is broken".

use axum::{http::StatusCode, Json};
use serde_json::{json, Value};
use std::io::{Cursor, Read, Seek};

/// Mimetype entry every ODF text package carries (stored, first entry).
const ODT_MIMETYPE: &str = "application/vnd.oasis.opendocument.text";
/// OLE2 compound-file magic: legacy Word `.doc` (also `.xls`/`.msi`).
const CDF_MAGIC: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

/// What the bytes are, judged by signature/payload and never by extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetectedFormat {
    /// Real OOXML Word package: `[Content_Types].xml` + `word/document.xml`.
    Docx,
    /// OpenDocument Text package (`application/vnd.oasis.opendocument.text`).
    Odt,
    /// Legacy binary Word document (OLE2 compound file).
    Doc,
    /// Rich Text Format.
    Rtf,
    /// PDF (`%PDF-` signature).
    Pdf,
    /// A ZIP that is neither OOXML Word nor ODF text.
    Zip,
    /// Decodes as UTF-8 text and carries no known binary signature.
    Text,
    /// Nothing recognisable (empty or binary).
    Unknown,
}

impl DetectedFormat {
    /// Stable label used in refusals and logs.
    pub fn label(self) -> &'static str {
        match self {
            Self::Docx => "docx",
            Self::Odt => "odt",
            Self::Doc => "doc",
            Self::Rtf => "rtf",
            Self::Pdf => "pdf",
            Self::Zip => "zip",
            Self::Text => "text",
            Self::Unknown => "unknown",
        }
    }

    fn from_extension(extension: &str) -> Option<Self> {
        match extension {
            "docx" => Some(Self::Docx),
            "odt" => Some(Self::Odt),
            "doc" => Some(Self::Doc),
            "rtf" => Some(Self::Rtf),
            "pdf" => Some(Self::Pdf),
            _ => None,
        }
    }

    /// Formats that a Document editor may meet under a document extension.
    fn is_document_extension(extension: &str) -> bool {
        Self::from_extension(extension).is_some()
    }
}

/// A refused open/import/save: the bytes are not OOXML DOCX.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatRefusal {
    /// What the bytes actually are (or, when unrecognisable, what the key says).
    pub detected: DetectedFormat,
    /// Extension the object/key claims, lowercased, without the dot.
    pub extension: String,
    pub bucket: String,
    pub key: String,
}

impl FormatRefusal {
    /// Classify `bytes` and build the refusal for one target object.
    pub fn refuse(bytes: &[u8], bucket: &str, key: &str) -> Self {
        let extension = extension_of(key);
        let detected = detect(bytes);
        // Prefer the signature. Only when it is not a format at all (text,
        // unknown) fall back to the claimed extension, so a `.odt` that happens
        // to be plain text is still named "odt" for the user.
        let detected = match detected {
            DetectedFormat::Text | DetectedFormat::Unknown => {
                DetectedFormat::from_extension(&extension).unwrap_or(detected)
            }
            other => other,
        };
        Self {
            detected,
            extension,
            bucket: bucket.to_string(),
            key: key.to_string(),
        }
    }

    /// Stable machine code. ODT has its own code so the editor can say what the
    /// file is; every other non-DOCX payload is a plain unsupported format.
    pub fn code(&self) -> &'static str {
        match self.detected {
            DetectedFormat::Odt => "doc_format_odt",
            _ => "doc_format_unsupported",
        }
    }

    /// The DOCX parser cannot read this payload: 415, never 422/500.
    pub fn status(&self) -> StatusCode {
        StatusCode::UNSUPPORTED_MEDIA_TYPE
    }

    pub fn message(&self) -> String {
        match self.detected {
            DetectedFormat::Odt => format!(
                "This is an ODT (OpenDocument Text) file, not a DOCX; Docs cannot open .{} files here",
                self.extension
            ),
            other => format!(
                "Docs can only open real .docx files; this is {}{}",
                other.label(),
                if self.extension.is_empty() {
                    String::new()
                } else {
                    format!(" (named .{})", self.extension)
                }
            ),
        }
    }

    /// JSON error body. The target names only the object the caller already
    /// asked for, so echoing it leaks nothing new.
    pub fn body(&self) -> Value {
        json!({
            "error": self.message(),
            "code": self.code(),
            "detected_format": self.detected.label(),
            "extension": self.extension,
            "supported_formats": ["docx"],
            "target": { "bucket": self.bucket, "path": self.key },
        })
    }

    pub fn into_response(self) -> (StatusCode, Json<Value>) {
        let status = self.status();
        (status, Json(self.body()))
    }
}

/// Accept only a real OOXML Word package. Used by the Drive open handler, the
/// import path and the save-back before the DOCX parser/patcher runs.
pub fn accept_docx(bytes: &[u8], bucket: &str, key: &str) -> Result<(), FormatRefusal> {
    match detect(bytes) {
        DetectedFormat::Docx => Ok(()),
        _ => Err(FormatRefusal::refuse(bytes, bucket, key)),
    }
}

/// Classify a document payload by its bytes.
pub fn detect(bytes: &[u8]) -> DetectedFormat {
    if bytes.starts_with(b"%PDF-") {
        return DetectedFormat::Pdf;
    }
    if bytes.starts_with(b"PK\x03\x04") {
        return detect_zip(bytes);
    }
    if bytes.starts_with(&CDF_MAGIC) {
        return DetectedFormat::Doc;
    }
    // `{\rtf` — the RTF header is not terminated by a newline reliably, so the
    // first five bytes are the whole signature.
    if bytes.starts_with(b"{\\rtf") {
        return DetectedFormat::Rtf;
    }
    if !bytes.is_empty() && std::str::from_utf8(bytes).is_ok() {
        return DetectedFormat::Text;
    }
    DetectedFormat::Unknown
}

fn detect_zip(bytes: &[u8]) -> DetectedFormat {
    let mut archive = match zip::ZipArchive::new(Cursor::new(bytes)) {
        Ok(archive) => archive,
        Err(_) => return DetectedFormat::Zip,
    };

    if let Some(mimetype) = read_prefix(&mut archive, "mimetype", 128) {
        if String::from_utf8_lossy(&mimetype).trim() == ODT_MIMETYPE {
            return DetectedFormat::Odt;
        }
    }
    // Some producers omit/compress `mimetype`; the ODF body parts are then the
    // only reliable signal.
    if has_entry(&mut archive, "content.xml") && has_entry(&mut archive, "META-INF/manifest.xml") {
        return DetectedFormat::Odt;
    }
    if has_entry(&mut archive, "[Content_Types].xml")
        && has_entry(&mut archive, "word/document.xml")
    {
        return DetectedFormat::Docx;
    }
    DetectedFormat::Zip
}

fn has_entry<R: Read + Seek>(archive: &mut zip::ZipArchive<R>, name: &str) -> bool {
    archive.by_name(name).is_ok()
}

/// Read at most `max` bytes of one entry, so a bomb cannot balloon here.
fn read_prefix<R: Read + Seek>(
    archive: &mut zip::ZipArchive<R>,
    name: &str,
    max: u64,
) -> Option<Vec<u8>> {
    let file = archive.by_name(name).ok()?;
    let mut buf = Vec::new();
    file.take(max).read_to_end(&mut buf).ok()?;
    Some(buf)
}

fn extension_of(key: &str) -> String {
    let name = key.rsplit('/').next().unwrap_or(key);
    match name.rsplit_once('.') {
        Some((_, extension)) => extension.to_lowercase(),
        None => String::new(),
    }
}

/// Whether a save-back key claims one of the document formats the gate knows.
/// Non-document extensions keep their existing "not representable" refusal.
pub fn is_document_extension(key: &str) -> bool {
    DetectedFormat::is_document_extension(&extension_of(key))
}

#[cfg(test)]
#[path = "doc_format_gate_tests.rs"]
mod tests;
