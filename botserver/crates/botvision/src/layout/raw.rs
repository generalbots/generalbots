//! Raw page capture, shared by the PDF text layer and the OCR engine (#3091).
//!
//! Both sources are normalised into [`NormalizedWord`]s inside the page's
//! visual frame, so block building, table detection, reading order and the
//! renderers never branch on where the geometry came from.

use super::geometry;
use super::types::BoundingBox;

/// One word in the page's unrotated, `y`-down user space.
#[derive(Debug, Clone, PartialEq)]
pub struct RawWord {
    pub text: String,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub font_size: f32,
    /// True when the collector saw a line break before this word.
    pub starts_line: bool,
}

/// A page image lifted from a scanned PDF, ready to be handed to the OCR
/// engine. The bytes are the page's own embedded image stream, untouched: the
/// engine decodes them, the parser never does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageImage {
    /// Encoded image bytes as stored in the PDF (a complete JPEG stream).
    pub data: Vec<u8>,
    /// Media type of [`PageImage::data`].
    pub mime_type: &'static str,
}

/// One page before rotation normalisation.
#[derive(Debug, Clone)]
pub struct RawPage {
    pub page: u32,
    /// Media box width, in points.
    pub width: f32,
    /// Media box height, in points.
    pub height: f32,
    pub rotation_deg: u32,
    pub words: Vec<RawWord>,
    /// Sanitized reason when the page's text layer could not be read.
    pub error: Option<String>,
    /// Embedded page image, when the page is a scan with no text layer.
    pub image: Option<PageImage>,
}

/// One word inside the normalised visual frame.
#[derive(Debug, Clone, PartialEq)]
pub struct NormalizedWord {
    pub text: String,
    pub bbox: BoundingBox,
    /// Font height expressed as a fraction of the visual page height.
    pub font_ratio: f32,
    pub starts_line: bool,
}

/// A page expressed in the normalised visual frame.
#[derive(Debug, Clone)]
pub struct NormalizedPage {
    pub page: u32,
    /// Visual frame width, in points or pixels.
    pub width: f32,
    /// Visual frame height, in points or pixels.
    pub height: f32,
    pub rotation_deg: u32,
    pub words: Vec<NormalizedWord>,
    /// Sanitized reason when the text layer could not be read.
    pub error: Option<String>,
}

impl RawPage {
    /// Rotates, flips and scales every word into the visual frame.
    pub fn normalize(&self) -> NormalizedPage {
        let (visual_width, visual_height) =
            geometry::visual_page_size(self.rotation_deg, self.width, self.height);
        let words = self
            .words
            .iter()
            .map(|word| {
                let ((x0, y0, x1, y1), _, _) = geometry::visual_rect(
                    word.x0,
                    word.y0,
                    word.x1,
                    word.y1,
                    self.rotation_deg,
                    self.width,
                    self.height,
                );
                NormalizedWord {
                    text: word.text.clone(),
                    bbox: BoundingBox::from_corners(
                        x0 / visual_width.max(1.0),
                        y0 / visual_height.max(1.0),
                        x1 / visual_width.max(1.0),
                        y1 / visual_height.max(1.0),
                    ),
                    font_ratio: word.font_size / visual_height.max(1.0),
                    starts_line: word.starts_line,
                }
            })
            .collect();
        NormalizedPage {
            page: self.page,
            width: visual_width,
            height: visual_height,
            rotation_deg: self.rotation_deg,
            words,
            error: self.error.clone(),
        }
    }
}

impl NormalizedPage {
    /// True when the page has no measurable text.
    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }
}
