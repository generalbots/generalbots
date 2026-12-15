//! PDF façade re-exported by the data exporters.

use botsheet_core::types::Spreadsheet;

pub fn export_to_pdf_data(sheet: &Spreadsheet) -> Result<Vec<u8>, String> {
    crate::pdf::export_pdf(sheet)
}

pub fn export_to_pdf_data_with(
    sheet: &Spreadsheet,
    landscape: bool,
    scale: f32,
    watermark: Option<&str>,
) -> Result<Vec<u8>, String> {
    export_to_pdf_data_with_pages(sheet, landscape, scale, watermark).map(|(bytes, _pages)| bytes)
}

/// Same rendering as [`export_to_pdf_data_with`], plus the page count the
/// print preview needs. The preview and the download share this path.
pub fn export_to_pdf_data_with_pages(
    sheet: &Spreadsheet,
    landscape: bool,
    scale: f32,
    watermark: Option<&str>,
) -> Result<(Vec<u8>, usize), String> {
    crate::pdf::export_pdf_with_pages(
        sheet,
        crate::pdf::PdfOptions::new(landscape, scale, watermark.map(str::to_string)),
    )
}
