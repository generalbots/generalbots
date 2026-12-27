//! Legacy binary workbook import (`.xls` BIFF8 / `.xlsb` BIFF12).
//!
//! `calamine` gives values and formulas for both formats, but no styling, no
//! merged ranges and no layout. This importer therefore runs two passes: the
//! reader for cell values/formulas, and a narrow record scanner
//! ([`biff8`] / [`xlsb_layout`]) for the layout the reader ignores. Whatever the
//! scan cannot recover is listed in the typed [`ImportReport`] instead of being
//! dropped silently (#3194).
//!
//! Memory stays bounded: the upload is checked against the shared import budget
//! before anything is parsed, the container stream is length-checked before it
//! is read whole, and per-sheet cells/merges stop at the same caps the OOXML
//! importer enforces. Every refusal is a typed [`BinaryImportError`].

mod biff8;
mod biff8_fields;
mod biff8_palette;
mod biff8_sheet;
mod biff8_style;
mod calamine_cells;
mod limits;
#[cfg(test)]
mod tests;
mod xlsb_layout;
#[cfg(test)]
mod xlsb_records;

use botsheet_core::types::{DropReason, ImportFeature, ImportReport, Worksheet};
use calamine_cells::{apply_layout, base_worksheet, sort_dedup, CellOrigin};
use limits::{BinaryImportError, BinaryLimits};

pub use limits::{MAX_IMPORT_CELLS_PER_SHEET, MAX_MERGES_PER_SHEET};

/// The worksheets of a binary workbook plus the report of what survived.
#[derive(Debug, Clone)]
pub struct BinaryImport {
    pub worksheets: Vec<Worksheet>,
    pub report: ImportReport,
}

/// Reads a `.xls`/`.xlsb` workbook with the runtime import limits.
pub fn parse_binary_with_report(
    bytes: &[u8],
    format: &str,
) -> Result<BinaryImport, BinaryImportError> {
    parse_binary_with_limits(bytes, format, &BinaryLimits::from_environment())
}

/// Reads a `.xls`/`.xlsb` workbook with explicit limits (testable boundary).
pub fn parse_binary_with_limits(
    bytes: &[u8],
    format: &str,
    limits: &BinaryLimits,
) -> Result<BinaryImport, BinaryImportError> {
    let size = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if !limits.admits_bytes(size) {
        return Err(BinaryImportError::TooManyBytes {
            bytes: size,
            limit: limits.max_bytes,
        });
    }
    match format {
        "xls" => parse_xls(bytes, limits),
        "xlsb" => parse_xlsb(bytes, limits),
        other => Err(BinaryImportError::Unreadable {
            format: "xls",
            detail: format!("unsupported binary format '{other}'"),
        }),
    }
}

/// Backwards-compatible entry point: worksheets only, error as a message.
pub fn parse_binary_to_worksheets(bytes: &[u8], format: &str) -> Result<Vec<Worksheet>, String> {
    match parse_binary_with_report(bytes, format) {
        Ok(import) => {
            log::info!("binary import: {}", import.report.summary());
            Ok(import.worksheets)
        }
        Err(error) => Err(error.message()),
    }
}

fn parse_xls(bytes: &[u8], limits: &BinaryLimits) -> Result<BinaryImport, BinaryImportError> {
    use calamine::{Reader, Xls};

    let layout = biff8::read(bytes, limits)?;
    let mut parsed: Xls<_> =
        calamine::open_workbook_from_rs(std::io::Cursor::new(bytes)).map_err(|error| {
            BinaryImportError::Unreadable {
                format: "xls",
                detail: format!("{error:?}"),
            }
        })?;

    let mut worksheets = Vec::new();
    let mut report = ImportReport::new("xls");
    let (mut values, mut formulas) = (0usize, 0usize);
    let (mut styled, mut formatted) = (0usize, 0usize);
    let (mut merges, mut widths, mut heights, mut hidden) = (0usize, 0usize, 0usize, 0usize);
    let (mut frozen, mut protected, mut invisible) = (0usize, 0usize, 0usize);
    for name in parsed.sheet_names() {
        let mut worksheet = base_worksheet(
            &mut parsed, &name, limits, &mut values, &mut formulas, CellOrigin::Range,
        )?;
        if let Some(sheet) = layout.sheets.get(&name) {
            let counts = apply_layout(&mut worksheet, sheet, &layout.styles);
            styled += counts.styled;
            formatted += counts.formatted;
            merges += sheet.merges.len();
            widths += sheet.column_widths.len();
            heights += sheet.row_heights.len();
            hidden += sheet.hidden_rows.len() + sheet.hidden_columns.len();
            frozen += usize::from(sheet.frozen_rows.is_some() || sheet.frozen_cols.is_some());
            protected += usize::from(sheet.protection.is_some());
            invisible += usize::from(sheet.sheet_state.is_some());
            worksheet.sheet_state = sheet.sheet_state.clone();
            worksheet.protection = sheet.protection.clone();
            worksheet.frozen_rows = sheet.frozen_rows;
            worksheet.frozen_cols = sheet.frozen_cols;
            if !sheet.merges.is_empty() {
                worksheet.merged_cells = Some(sheet.merges.clone());
            }
            if !sheet.column_widths.is_empty() {
                worksheet.column_widths = Some(sheet.column_widths.clone());
            }
            if !sheet.row_heights.is_empty() {
                worksheet.row_heights = Some(sheet.row_heights.clone());
            }
            if !sheet.hidden_rows.is_empty() {
                worksheet.hidden_rows = Some(sort_dedup(&sheet.hidden_rows));
            }
            if !sheet.hidden_columns.is_empty() {
                worksheet.hidden_columns = Some(sort_dedup(&sheet.hidden_columns));
            }
        }
        worksheets.push(worksheet);
    }
    if worksheets.is_empty() {
        return Err(BinaryImportError::Unreadable {
            format: "xls",
            detail: "no worksheets found".to_string(),
        });
    }
    if layout.charts > 0 {
        log::info!(
            "xls import: {} chart substream(s) not modelled",
            layout.charts
        );
    }

    report
        .keep(ImportFeature::Values, values)
        .keep(ImportFeature::Formulas, formulas)
        .keep(ImportFeature::CellStyles, styled)
        .keep(ImportFeature::NumberFormats, formatted)
        .keep(ImportFeature::MergedCells, merges)
        .keep(ImportFeature::ColumnWidths, widths)
        .keep(ImportFeature::RowHeights, heights)
        .keep(ImportFeature::HiddenRowsColumns, hidden)
        .keep(ImportFeature::FrozenPanes, frozen)
        .keep(ImportFeature::SheetNames, worksheets.len())
        .keep(ImportFeature::SheetVisibility, invisible)
        .keep(ImportFeature::Protection, protected);
    for (feature, reason) in DROPPED_BIFF8 {
        report.drop_feature(feature, reason);
    }
    Ok(BinaryImport { worksheets, report })
}

fn parse_xlsb(bytes: &[u8], limits: &BinaryLimits) -> Result<BinaryImport, BinaryImportError> {
    use calamine::{Reader, Xlsb};

    let layout = xlsb_layout::read(bytes, limits)?;
    let mut parsed: Xlsb<_> = calamine::open_workbook_from_rs(std::io::Cursor::new(bytes))
        .map_err(|error| BinaryImportError::Unreadable {
            format: "xlsb",
            detail: format!("{error:?}"),
        })?;

    // `calamine` does expose sheet visibility for `.xlsb`, so the model keeps it
    // even though the record scanner is not needed for it.
    let visibility: Vec<Option<String>> = parsed
        .sheets_metadata()
        .iter()
        .map(|sheet| match sheet.visible {
            calamine::SheetVisible::Hidden => Some("hidden".to_string()),
            calamine::SheetVisible::VeryHidden => Some("veryHidden".to_string()),
            _ => None,
        })
        .collect();

    let mut worksheets = Vec::new();
    let mut report = ImportReport::new("xlsb");
    let (mut values, mut formulas, mut merges, mut formatted) = (0usize, 0usize, 0usize, 0usize);
    let (mut heights, mut widths, mut hidden) = (0usize, 0usize, 0usize);
    let mut invisible = 0usize;
    for (index, name) in parsed.sheet_names().into_iter().enumerate() {
        let mut worksheet = base_worksheet(
            &mut parsed, &name, limits, &mut values, &mut formulas, CellOrigin::Worksheet,
        )?;
        worksheet.sheet_state = visibility.get(index).cloned().flatten();
        invisible += usize::from(worksheet.sheet_state.is_some());
        if let Some(part) = layout.sheets.get(&name) {
            heights += part.row_heights.len();
            widths += part.column_widths.len();
            hidden += part.hidden_rows.len() + part.hidden_columns.len();
            if !part.row_heights.is_empty() {
                worksheet.row_heights = Some(part.row_heights.clone());
            }
            if !part.column_widths.is_empty() {
                worksheet.column_widths = Some(part.column_widths.clone());
            }
            if !part.hidden_rows.is_empty() {
                worksheet.hidden_rows = Some(part.hidden_rows.iter().copied().collect());
            }
            if !part.hidden_columns.is_empty() {
                worksheet.hidden_columns = Some(part.hidden_columns.iter().copied().collect());
            }
            if let Some(reason) = part.row_loss {
                report.drop_feature(ImportFeature::RowHeights, reason);
                report.drop_feature(ImportFeature::HiddenRowsColumns, reason);
            }
            if let Some(reason) = part.column_loss {
                report.drop_feature(ImportFeature::ColumnWidths, reason);
                report.drop_feature(ImportFeature::HiddenRowsColumns, reason);
            }
            merges += part.merges.len();
            if !part.merges.is_empty() {
                worksheet.merged_cells = Some(part.merges.clone());
            }
            for &(row, col) in part.cell_formats.keys() {
                if let Some(code) = layout.format_code(&name, row, col) {
                    worksheet
                        .data
                        .entry(format!("{row},{col}"))
                        .or_default()
                        .format = Some(code);
                    formatted += 1;
                }
            }
        } else {
            report.drop_feature(ImportFeature::ColumnWidths, DropReason::Malformed);
            report.drop_feature(ImportFeature::RowHeights, DropReason::Malformed);
            report.drop_feature(ImportFeature::HiddenRowsColumns, DropReason::Malformed);
        }
        worksheets.push(worksheet);
    }
    if worksheets.is_empty() {
        return Err(BinaryImportError::Unreadable {
            format: "xlsb",
            detail: "no worksheets found".to_string(),
        });
    }

    report
        .keep(ImportFeature::Values, values)
        .keep(ImportFeature::Formulas, formulas)
        .keep(ImportFeature::MergedCells, merges)
        .keep(ImportFeature::ColumnWidths, widths)
        .keep(ImportFeature::RowHeights, heights)
        .keep(ImportFeature::HiddenRowsColumns, hidden)
        .keep(ImportFeature::NumberFormats, formatted)
        .keep(ImportFeature::SheetNames, worksheets.len())
        .keep(ImportFeature::SheetVisibility, invisible);
    for (feature, reason) in DROPPED_XLSB {
        report.drop_feature(feature, reason);
    }
    Ok(BinaryImport { worksheets, report })
}

/// Features a BIFF8 import does not carry: the format has them, the model has
/// no place for them yet.
const DROPPED_BIFF8: [(ImportFeature, DropReason); 13] = [
    (ImportFeature::Charts, DropReason::NotModelled),
    (ImportFeature::Images, DropReason::NotModelled),
    (ImportFeature::Comments, DropReason::NotModelled),
    (ImportFeature::Hyperlinks, DropReason::NotModelled),
    (ImportFeature::RichText, DropReason::NotModelled),
    (ImportFeature::ConditionalFormats, DropReason::NotModelled),
    (ImportFeature::DataValidations, DropReason::NotModelled),
    (ImportFeature::Tables, DropReason::NotInFormat),
    (ImportFeature::PrintSetup, DropReason::NotModelled),
    (ImportFeature::ArrayFormulas, DropReason::NotModelled),
    (ImportFeature::ExternalLinks, DropReason::NotModelled),
    (ImportFeature::NamedRanges, DropReason::NotModelled),
    (ImportFeature::PivotTables, DropReason::NotModelled),
];

/// Features a BIFF12 import does not carry. `calamine` exposes no cell-style
/// or pane table for `.xlsb`, so those are absent *by format reader*, not
/// merely unmodelled; widths, heights, hidden flags, merges and number formats
/// are recovered from the record streams by [`xlsb_layout`].
const DROPPED_XLSB: [(ImportFeature, DropReason); 12] = [
    (ImportFeature::CellStyles, DropReason::NotInFormat),
    (ImportFeature::FrozenPanes, DropReason::NotInFormat),
    (ImportFeature::Charts, DropReason::NotModelled),
    (ImportFeature::Images, DropReason::NotModelled),
    (ImportFeature::Comments, DropReason::NotModelled),
    (ImportFeature::Hyperlinks, DropReason::NotModelled),
    (ImportFeature::RichText, DropReason::NotModelled),
    (ImportFeature::ConditionalFormats, DropReason::NotModelled),
    (ImportFeature::DataValidations, DropReason::NotModelled),
    (ImportFeature::PrintSetup, DropReason::NotModelled),
    (ImportFeature::ArrayFormulas, DropReason::NotModelled),
    (ImportFeature::PivotTables, DropReason::NotModelled),
];
