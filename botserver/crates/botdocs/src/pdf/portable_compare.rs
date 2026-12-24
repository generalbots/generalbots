//! Comparison adapter from laid-out Docs PDF pages into the portable oracle.
//!
//! The adapter reuses the unchanged PDF layout pages, projects them through
//! [`super::portable::pdf_pages_to_display_list`] and converts the resulting
//! display list into semantic preview nodes for `botooxml::compare_office`.

use botooxml::compare_office::{docs_display_list_output, OfficePreviewOutput};

use super::model::Page;
use super::portable::{pdf_pages_to_display_list, PdfDisplayListError};

/// Projects laid-out PDF pages into the compare oracle's semantic preview.
///
/// No PDF bytes are regenerated or modified; callers keep the same pages for
/// the existing writer and only gain a comparison-ready semantic projection.
pub fn pdf_pages_preview_output(
    pages: &[Page],
    source_revision: u64,
) -> Result<OfficePreviewOutput, PdfDisplayListError> {
    let render = pdf_pages_to_display_list(pages, source_revision)?;
    Ok(docs_display_list_output(&render))
}

#[cfg(test)]
#[path = "portable_compare_tests.rs"]
mod tests;
