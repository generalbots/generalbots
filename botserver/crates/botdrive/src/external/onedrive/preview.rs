//! How the Integrations window can preview a OneDrive item (#3143).
//!
//! The window shows images, PDFs and text inline; an Office document is shown
//! as a typed document with a download link (Graph has no inline renderer for
//! it); anything else is download-only. The classification is a pure decision
//! over the reported MIME type and the name, so it is asserted without a
//! network.

/// How the Integrations window can preview an item.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PreviewKind {
    /// No inline preview; only download.
    #[default]
    None,
    /// An image (`image/*`).
    Image,
    /// A PDF.
    Pdf,
    /// Plain text or a text-based format.
    Text,
    /// An Office document: shown as a typed document with a download link.
    Office,
    /// Some other binary: download only.
    Other,
}

impl PreviewKind {
    /// Stable code for the API body.
    pub const fn code(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Image => "image",
            Self::Pdf => "pdf",
            Self::Text => "text",
            Self::Office => "office",
            Self::Other => "other",
        }
    }

    /// True when this kind renders inside the window.
    pub const fn inline(self) -> bool {
        matches!(self, Self::Image | Self::Pdf | Self::Text)
    }
}

/// MIME/extension based preview classification.
pub fn preview_kind(mime: Option<&str>, name: &str) -> PreviewKind {
    let mime = mime.unwrap_or("").to_ascii_lowercase();
    if mime.starts_with("image/") {
        return PreviewKind::Image;
    }
    if mime == "application/pdf" {
        return PreviewKind::Pdf;
    }
    if mime.starts_with("text/")
        || matches!(
            mime.as_str(),
            "application/json" | "application/xml" | "application/x-yaml"
        )
    {
        return PreviewKind::Text;
    }
    if is_office_name(name) || mime.contains("officedocument") || mime.contains("ms-office") {
        return PreviewKind::Office;
    }
    if mime.is_empty() {
        PreviewKind::None
    } else {
        PreviewKind::Other
    }
}

/// True when the extension is an Office document. The extension is checked as
/// well as the MIME type because Graph reports `application/octet-stream` for
/// some uploads.
pub fn is_office_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let Some((_, extension)) = lower.rsplit_once('.') else {
        return false;
    };
    matches!(
        extension,
        "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "vsd" | "vsdx" | "one" | "csv"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mime_and_extension_choose_the_preview() {
        assert_eq!(preview_kind(Some("image/png"), "a.png"), PreviewKind::Image);
        assert_eq!(preview_kind(Some("text/plain"), "a.txt"), PreviewKind::Text);
        assert_eq!(
            preview_kind(Some("application/octet-stream"), "budget.xlsx"),
            PreviewKind::Office
        );
        assert_eq!(
            preview_kind(Some("application/zip"), "a.zip"),
            PreviewKind::Other
        );
        assert_eq!(preview_kind(None, "no-extension"), PreviewKind::None);
        assert!(PreviewKind::Pdf.inline());
        assert!(!PreviewKind::Office.inline());
    }
}
