//! Print layout selected in the sheet print dialog.

/// Print layout selected in the sheet print dialog.
#[derive(Debug, Clone)]
pub struct PdfOptions {
    pub landscape: bool,
    /// 0.1–2.0 (10%–200%); scales the grid metrics, never the page.
    pub scale: f32,
    /// Classification watermark stamped on every page (#3198). `None` when the
    /// workbook policy does not require one.
    pub watermark: Option<String>,
}

impl Default for PdfOptions {
    fn default() -> Self {
        Self {
            landscape: false,
            scale: 1.0,
            watermark: None,
        }
    }
}

impl PdfOptions {
    /// Portrait/landscape with an optional watermark; `scale` is clamped by the
    /// writer to the 0.1–2.0 range (10%–200%) it honours.
    #[must_use]
    pub fn new(landscape: bool, scale: f32, watermark: Option<String>) -> Self {
        Self {
            landscape,
            scale,
            watermark,
        }
    }
}
