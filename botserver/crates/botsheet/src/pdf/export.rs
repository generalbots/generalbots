//! PDF entry points.

use botsheet_core::types::Spreadsheet;

use super::options::PdfOptions;
use super::writer::PdfWriter;

/// Renders every worksheet of the spreadsheet as paginated PDF bytes.
pub fn export_pdf(sheet: &Spreadsheet) -> Result<Vec<u8>, String> {
    export_pdf_with(sheet, PdfOptions::default())
}

pub fn export_pdf_with(sheet: &Spreadsheet, options: PdfOptions) -> Result<Vec<u8>, String> {
    export_pdf_with_pages(sheet, options).map(|(bytes, _pages)| bytes)
}

/// Renders every worksheet and reports the page count of the produced PDF.
///
/// The print preview shows the count and the download streams the same bytes,
/// so both go through this one function and can never disagree.
pub fn export_pdf_with_pages(
    sheet: &Spreadsheet,
    options: PdfOptions,
) -> Result<(Vec<u8>, usize), String> {
    let mut writer = PdfWriter::new(options);
    for worksheet in &sheet.worksheets {
        writer.add_worksheet(worksheet.name.as_str(), &worksheet.data)?;
    }
    if writer.page_count() == 0 {
        writer.add_blank_page(sheet.name.as_str());
    }
    let pages = writer.page_count();
    Ok((writer.finish(), pages))
}
