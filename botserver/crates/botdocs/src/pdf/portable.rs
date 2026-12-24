//! Adapter from the Docs PDF layout model to the portable `botooxml` display list.
//!
//! The adapter projects the already paginated [`Page`] model (PDF points,
//! bottom-left origin) into versioned display-list records (CSS pixels,
//! top-left origin). It does not mutate pages or replace the existing PDF
//! writer: the current PDF generation path keeps consuming the same [`Page`]
//! values and produces identical bytes. Callers that need a portable render
//! representation can convert pages, or validate a whole render through
//! [`render_pdf_display_list`] and still receive the unchanged PDF bytes.

use std::fmt;

use super::model::Page;
use super::{PdfError, PdfOptions};
use botooxml::display_list::{
    DisplayList, DisplayListError, NodeId, Page as DisplayPage, Point, Rect, RenderDiagnostic,
    RenderOutput, Size, Viewport, DISPLAY_LIST_VERSION,
};
use botooxml::units::{ScaleMetadata, UnitError};

#[path = "portable_items.rs"]
mod items;

/// Failure while projecting the Docs PDF model into a portable display list.
#[derive(Debug, Clone, PartialEq)]
pub enum PdfDisplayListError {
    /// A PDF point/unit conversion refused a non-finite or out-of-range value.
    Unit(UnitError),
    /// The resulting display list failed the shared validator.
    DisplayList(DisplayListError),
    /// A PDF model field is non-finite or geometrically invalid.
    InvalidGeometry(&'static str),
    /// More pages than a `PageId` can identify.
    TooManyPages,
    /// More display-list nodes than a `NodeId` can identify.
    TooManyNodes,
    /// Strict PDF layout refused an unsupported block.
    Pdf(PdfError),
}

impl fmt::Display for PdfDisplayListError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PdfDisplayListError::Unit(error) => write!(f, "PDF unit conversion failed: {error}"),
            PdfDisplayListError::DisplayList(error) => {
                write!(f, "portable display list validation failed: {error}")
            }
            PdfDisplayListError::InvalidGeometry(label) => {
                write!(f, "invalid PDF geometry: {label}")
            }
            PdfDisplayListError::TooManyPages => write!(f, "too many PDF pages for a display list"),
            PdfDisplayListError::TooManyNodes => {
                write!(f, "too many PDF items for a display list")
            }
            PdfDisplayListError::Pdf(error) => write!(f, "PDF layout failed: {}", error.message()),
        }
    }
}

impl std::error::Error for PdfDisplayListError {}

impl From<UnitError> for PdfDisplayListError {
    fn from(error: UnitError) -> Self {
        Self::Unit(error)
    }
}

impl From<DisplayListError> for PdfDisplayListError {
    fn from(error: DisplayListError) -> Self {
        Self::DisplayList(error)
    }
}

impl From<PdfError> for PdfDisplayListError {
    fn from(error: PdfError) -> Self {
        Self::Pdf(error)
    }
}

/// Versioned portable display list built from laid-out PDF pages.
///
/// Every page gets one viewport at 100% zoom. Lines become one text run per
/// styled segment, images keep their placement and alternative text (image
/// bytes stay referenced by a deterministic image id, never embedded in the
/// portable record), and rules become stroked closed paths. The result is
/// validated with [`RenderOutput::validate`] before it is returned.
pub fn pdf_pages_to_display_list(
    pages: &[Page],
    source_revision: u64,
) -> Result<RenderOutput, PdfDisplayListError> {
    let mut list = DisplayList::empty();
    list.version = DISPLAY_LIST_VERSION;
    let mut next_id: NodeId = 1;
    let mut has_glyphs = false;

    for (page_index, page) in pages.iter().enumerate() {
        let page_id = items::page_id(page_index)?;
        let width_pt = items::to_f64(page.width, "page width")?;
        let height_pt = items::to_f64(page.height, "page height")?;
        let width_css_px = items::length_points_to_css_px(width_pt, "page width")?;
        let height_css_px = items::length_points_to_css_px(height_pt, "page height")?;
        let scale = Some(ScaleMetadata::unity());

        list.pages.push(DisplayPage {
            id: page_id,
            bounds_css_px: Rect::new(0.0, 0.0, width_css_px, height_css_px),
            scale,
        });
        list.viewports.push(Viewport {
            page: page_id,
            origin_css_px: Point {
                x_css_px: 0.0,
                y_css_px: 0.0,
            },
            size_css_px: Size {
                width_css_px,
                height_css_px,
            },
            zoom: 1.0,
            scale,
        });

        for line in &page.lines {
            items::add_line(
                &mut list,
                &mut next_id,
                height_pt,
                line,
                &mut has_glyphs,
            )?;
        }
        for (image_index, image) in page.images.iter().enumerate() {
            items::add_image(
                &mut list,
                &mut next_id,
                page_id,
                height_pt,
                image_index,
                image,
            )?;
        }
        for rule in &page.rules {
            items::add_rule(&mut list, &mut next_id, height_pt, rule)?;
        }
    }

    if has_glyphs {
        list.diagnostics.push(RenderDiagnostic {
            code: "pdf-glyph-advance-approximate".to_string(),
            message: "Docs PDF base-14 measure widths approximate glyph advances; glyph_index is a placeholder".to_string(),
            approximate: true,
        });
    }

    let output = RenderOutput {
        display_list: list,
        source_revision,
        approximations: Vec::new(),
    };
    output.validate()?;
    Ok(output)
}

/// Renders HTML to PDF and returns the validated portable display list beside
/// the unchanged PDF bytes.
///
/// The PDF bytes are produced by the same [`super::layout_pdf_pages`] and
/// [`super::writer::write_document`] stages as [`super::render_pdf`], so this
/// integration is an additive projection and never changes PDF output.
pub fn render_pdf_display_list(
    html: &str,
    options: &PdfOptions,
    source_revision: u64,
) -> Result<(Vec<u8>, RenderOutput), PdfDisplayListError> {
    let (pages, metadata) = super::layout_pdf_pages(html, options)?;
    let display_list = pdf_pages_to_display_list(&pages, source_revision)?;
    let pdf = super::writer::write_document(&pages, &metadata);
    Ok((pdf, display_list))
}

#[cfg(test)]
#[path = "portable_tests.rs"]
mod tests;
