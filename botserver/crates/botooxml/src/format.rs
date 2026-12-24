//! Envelope and document format types shared by the core.

/// Format the caller declares for an input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeclaredFormat {
    Auto,
    Docx,
    Xlsx,
    Pptx,
    Xml,
}

impl DeclaredFormat {
    /// Maps a file extension (with or without a leading dot) to a declaration.
    #[must_use]
    pub fn from_extension(extension: &str) -> Self {
        let ext = extension
            .trim()
            .trim_start_matches('.')
            .to_ascii_lowercase();
        match ext.as_str() {
            "docx" => Self::Docx,
            "xlsx" => Self::Xlsx,
            "pptx" => Self::Pptx,
            "xml" => Self::Xml,
            _ => Self::Auto,
        }
    }

    /// Stable label used in error messages.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Docx => "docx",
            Self::Xlsx => "xlsx",
            Self::Pptx => "pptx",
            Self::Xml => "xml",
        }
    }
}

/// Envelope detected from the leading bytes of an input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvelopeKind {
    /// ZIP container that must validate as an OPC package.
    OpcZip,
    /// Standalone XML document.
    Xml,
    /// OLE/CFB container (legacy binary or encrypted OOXML).
    Cfb,
    Unknown,
}

impl EnvelopeKind {
    /// Stable label used in error messages.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OpcZip => "opc_zip",
            Self::Xml => "xml",
            Self::Cfb => "cfb",
            Self::Unknown => "unknown",
        }
    }
}

/// Format recognized for an accepted document or package.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DocumentFormat {
    Docx,
    Xlsx,
    Pptx,
    Xml,
}

impl DocumentFormat {
    /// Stable label used in reports and identity bindings.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Docx => "docx",
            Self::Xlsx => "xlsx",
            Self::Pptx => "pptx",
            Self::Xml => "xml",
        }
    }

    /// True when the format is an OPC package.
    #[must_use]
    pub fn is_package(self) -> bool {
        !matches!(self, Self::Xml)
    }
}
