//! Input-envelope detection and validation before any reader accepts bytes.

use crate::error::CoreError;
use crate::format::{DeclaredFormat, DocumentFormat, EnvelopeKind};
use crate::limits::Limits;
use crate::opc::inventory::OpcPackage;
use crate::xml::XmlSourceMap;

/// An input that passed envelope validation and was reopened by its reader.
#[derive(Debug, Clone)]
pub enum ValidatedInput {
    Opc(Box<OpcPackage>),
    Xml(Box<XmlSourceMap>),
}

impl ValidatedInput {
    /// Recognized document format.
    #[must_use]
    pub fn document_format(&self) -> DocumentFormat {
        match self {
            Self::Opc(package) => package.document_format,
            Self::Xml(_) => DocumentFormat::Xml,
        }
    }

    /// Envelope that routed this input.
    #[must_use]
    pub fn envelope(&self) -> EnvelopeKind {
        match self {
            Self::Opc(_) => EnvelopeKind::OpcZip,
            Self::Xml(_) => EnvelopeKind::Xml,
        }
    }
}

/// Detects the envelope from bounded leading bytes without parsing.
#[must_use]
pub fn detect_envelope(bytes: &[u8]) -> EnvelopeKind {
    if bytes.starts_with(&[0x50, 0x4b, 0x03, 0x04])
        || bytes.starts_with(&[0x50, 0x4b, 0x05, 0x06])
        || bytes.starts_with(&[0x50, 0x4b, 0x07, 0x08])
    {
        return EnvelopeKind::OpcZip;
    }
    if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]) {
        return EnvelopeKind::Cfb;
    }
    let start = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        3
    } else {
        0
    };
    let mut pos = start;
    while pos < bytes.len() && matches!(bytes[pos], b' ' | b'\t' | b'\r' | b'\n') {
        pos += 1;
    }
    if pos < bytes.len() && bytes[pos] == b'<' {
        if let Some(&next) = bytes.get(pos + 1) {
            if next.is_ascii_alphabetic() || matches!(next, b'_' | b':' | b'?' | b'!') {
                return EnvelopeKind::Xml;
            }
        }
    }
    EnvelopeKind::Unknown
}

/// Routes bounded input to exactly one reader and enforces format/limits.
///
/// A ZIP candidate must validate as an OPC package; a standalone XML document
/// stays on the XML reader and never touches ZIP logic; CFB/OLE containers are
/// refused by the pure core.
pub fn validate_envelope(
    bytes: &[u8],
    declared: DeclaredFormat,
    limits: &Limits,
) -> Result<ValidatedInput, CoreError> {
    limits.check_input_len(bytes.len())?;
    let kind = detect_envelope(bytes);
    match declared {
        DeclaredFormat::Auto => {}
        DeclaredFormat::Xml => {
            if kind != EnvelopeKind::Xml {
                return Err(CoreError::TypeMismatch {
                    declared: declared.as_str(),
                    detected: kind.as_str(),
                });
            }
        }
        DeclaredFormat::Docx | DeclaredFormat::Xlsx | DeclaredFormat::Pptx => {
            if kind != EnvelopeKind::OpcZip {
                return Err(CoreError::TypeMismatch {
                    declared: declared.as_str(),
                    detected: kind.as_str(),
                });
            }
        }
    }
    match kind {
        EnvelopeKind::OpcZip => {
            let package = OpcPackage::parse(bytes.to_vec(), limits)?;
            let declared_matches = match declared {
                DeclaredFormat::Docx => package.document_format == DocumentFormat::Docx,
                DeclaredFormat::Xlsx => package.document_format == DocumentFormat::Xlsx,
                DeclaredFormat::Pptx => package.document_format == DocumentFormat::Pptx,
                DeclaredFormat::Xml => false,
                DeclaredFormat::Auto => true,
            };
            if !declared_matches && declared != DeclaredFormat::Auto && declared != DeclaredFormat::Xml {
                return Err(CoreError::TypeMismatch {
                    declared: declared.as_str(),
                    detected: package.document_format.as_str(),
                });
            }
            Ok(ValidatedInput::Opc(Box::new(package)))
        }
        EnvelopeKind::Xml => {
            let map = XmlSourceMap::parse(bytes, limits)?;
            Ok(ValidatedInput::Xml(Box::new(map)))
        }
        EnvelopeKind::Cfb => Err(CoreError::UnsupportedFormat(
            "CFB/OLE container is outside the pure OPC/XML core",
        )),
        EnvelopeKind::Unknown => Err(CoreError::InvalidEnvelope(
            "input is not a recognized OPC ZIP, XML or CFB envelope",
        )),
    }
}
