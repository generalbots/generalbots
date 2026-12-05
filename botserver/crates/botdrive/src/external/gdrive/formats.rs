//! Google-native formats and their export URLs (#3142).
//!
//! A Google Doc has no bytes of its own: importing one means asking Drive to
//! export it as a concrete format. This module owns that map, the file-name
//! extension rule and the two request URLs the import job uses. Kept apart from
//! [`super::transfer`] so the conflict and path rules stay readable.

/// Google Docs.
pub const GOOGLE_DOC: &str = "application/vnd.google-apps.document";
/// Google Sheets.
pub const GOOGLE_SHEET: &str = "application/vnd.google-apps.spreadsheet";
/// Google Slides.
pub const GOOGLE_SLIDES: &str = "application/vnd.google-apps.presentation";
/// Google Drawings.
pub const GOOGLE_DRAWING: &str = "application/vnd.google-apps.drawing";

/// A concrete format a Google-native item can be exported to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    /// Word document.
    Docx,
    /// Excel workbook.
    Xlsx,
    /// PowerPoint deck.
    Pptx,
    /// PDF.
    Pdf,
    /// CSV rows (Sheets only).
    Csv,
    /// Plain text.
    Txt,
    /// PNG image (Drawings only).
    Png,
    /// JPEG image (Drawings only).
    Jpeg,
}

impl ExportFormat {
    /// Short name used by the API and the file extension.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Docx => "docx",
            Self::Xlsx => "xlsx",
            Self::Pptx => "pptx",
            Self::Pdf => "pdf",
            Self::Csv => "csv",
            Self::Txt => "txt",
            Self::Png => "png",
            Self::Jpeg => "jpeg",
        }
    }

    /// Extension appended to the imported file name.
    pub const fn extension(self) -> &'static str {
        self.name()
    }

    /// MIME type sent to `files.export` and recorded on the GB object.
    pub const fn mime_type(self) -> &'static str {
        match self {
            Self::Docx => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            Self::Xlsx => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            Self::Pptx => {
                "application/vnd.openxmlformats-officedocument.presentationml.presentation"
            }
            Self::Pdf => "application/pdf",
            Self::Csv => "text/csv",
            Self::Txt => "text/plain",
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
        }
    }

    /// Parse a caller-supplied short name or full MIME type.
    pub fn parse(value: &str) -> Option<Self> {
        let value = value.trim().to_ascii_lowercase();
        match value.as_str() {
            "docx" | "word" => Some(Self::Docx),
            "xlsx" | "excel" => Some(Self::Xlsx),
            "pptx" | "powerpoint" => Some(Self::Pptx),
            "pdf" => Some(Self::Pdf),
            "csv" => Some(Self::Csv),
            "txt" | "text" => Some(Self::Txt),
            "png" => Some(Self::Png),
            "jpeg" | "jpg" => Some(Self::Jpeg),
            other => [
                Self::Docx,
                Self::Xlsx,
                Self::Pptx,
                Self::Pdf,
                Self::Csv,
                Self::Txt,
                Self::Png,
                Self::Jpeg,
            ]
            .into_iter()
            .find(|format| format.mime_type() == other),
        }
    }
}

/// Formats one Google-native type can become. A blob (PDF, DOCX, image, …) has
/// none: it is downloaded byte for byte.
pub fn export_formats(mime: &str) -> &'static [ExportFormat] {
    match mime {
        GOOGLE_DOC => &[ExportFormat::Docx, ExportFormat::Pdf, ExportFormat::Txt],
        GOOGLE_SHEET => &[ExportFormat::Xlsx, ExportFormat::Pdf, ExportFormat::Csv],
        GOOGLE_SLIDES => &[ExportFormat::Pptx, ExportFormat::Pdf, ExportFormat::Txt],
        GOOGLE_DRAWING => &[ExportFormat::Png, ExportFormat::Jpeg, ExportFormat::Pdf],
        _ => &[],
    }
}

/// The format used when the caller does not choose one.
pub fn default_export_format(mime: &str) -> Option<ExportFormat> {
    export_formats(mime).first().copied()
}

/// True when the MIME type is a Google-native document with no bytes of its own.
pub fn is_google_native(mime: &str) -> bool {
    mime.starts_with("application/vnd.google-apps.") && !export_formats(mime).is_empty()
}

/// `files.export` URL for a Google-native item.
pub fn export_url(file_id: &str, format: ExportFormat) -> String {
    format!(
        "https://www.googleapis.com/drive/v3/files/{}/export?mimeType={}",
        encode_id(file_id),
        encode_id(format.mime_type())
    )
}

/// `files.get?alt=media` URL for a blob.
pub fn media_download_url(file_id: &str) -> String {
    format!(
        "https://www.googleapis.com/drive/v3/files/{}?alt=media&supportsAllDrives=true",
        encode_id(file_id)
    )
}

fn encode_id(value: &str) -> String {
    super::parse::percent_encode(value)
}

/// Append the chosen extension to an imported item's name.
pub fn export_file_name(name: &str, format: ExportFormat) -> String {
    let trimmed = name.trim();
    let stem = trimmed
        .rsplit_once('.')
        .map(|(stem, _)| stem)
        .filter(|stem| !stem.is_empty())
        .unwrap_or(trimmed);
    if stem.is_empty() {
        format!("document.{}", format.extension())
    } else {
        format!("{stem}.{}", format.extension())
    }
}
