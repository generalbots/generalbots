//! Cell-level helpers shared by the `.xls` and `.xlsb` importers.
//!
//! The reader contributes values and formulas; the record scanners contribute
//! layout. Everything here is the bridge between the two: one calamine sheet
//! becomes a [`Worksheet`], and the BIFF8 XF of each cell record is applied on
//! top of it.

use super::biff8::SheetLayout;
use super::biff8_style::StyleTable;
use super::limits::{BinaryImportError, BinaryLimits};
use botsheet_core::engine::value::CellValue;
use botsheet_core::types::{CellData, Worksheet};

/// Style and number-format counts one sheet contributed to the report.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct LayoutCounts {
    pub(super) styled: usize,
    pub(super) formatted: usize,
}

/// The legacy XLS path retains its previous range-relative addressing.
/// XLSB layout records are absolute, so values and formulas need their own
/// offsets even if their first used cells differ.
#[derive(Clone, Copy)]
pub(super) enum CellOrigin {
    Range,
    Worksheet,
}

impl CellOrigin {
    fn offset(self, start: Option<(u32, u32)>) -> (usize, usize) {
        match (self, start) {
            (Self::Worksheet, Some((row, col))) => (row as usize, col as usize),
            _ => (0, 0),
        }
    }
}

/// Values and formulas of one sheet, exactly as the reader sees them.
///
/// The per-sheet cap is enforced while cells are retained, so a dense sheet is
/// refused before its `HashMap` grows past the ceiling (#3194).
pub(super) fn base_worksheet<R, RS>(
    workbook: &mut R,
    name: &str,
    limits: &BinaryLimits,
    values: &mut usize,
    formulas: &mut usize,
    origin: CellOrigin,
) -> Result<Worksheet, BinaryImportError>
where
    RS: std::io::Read + std::io::Seek,
    R: calamine::Reader<RS>,
{
    let mut worksheet = Worksheet {
        name: name.to_string(),
        ..Worksheet::default()
    };
    if let Ok(range) = workbook.worksheet_range(name) {
        let (top, left) = origin.offset(range.start());
        for (row, col, cell) in range.used_cells() {
            let (row, col) = (row + top, col + left);
            if worksheet.data.len() >= limits.max_cells_per_sheet {
                return Err(BinaryImportError::TooManyCells {
                    sheet: name.to_string(),
                    retained: worksheet.data.len(),
                    limit: limits.max_cells_per_sheet,
                });
            }
            let (value, typed) = calamine_cell(cell);
            if value.is_none() && typed.is_none() {
                continue;
            }
            *values += 1;
            worksheet.data.insert(
                format!("{row},{col}"),
                CellData {
                    value,
                    typed,
                    formula: None,
                    style: None,
                    format: None,
                    note: None,
                    locked: None,
                    has_comment: None,
                    array_formula_id: None,
                },
            );
        }
    }
    // Formulas (E9): calamine returns formula strings without the leading `=`.
    if let Ok(range) = workbook.worksheet_formula(name) {
        let (top, left) = origin.offset(range.start());
        for (row, col, formula) in range.used_cells() {
            let (row, col) = (row + top, col + left);
            if formula.is_empty() {
                continue;
            }
            *formulas += 1;
            worksheet
                .data
                .entry(format!("{row},{col}"))
                .or_default()
                .formula = Some(format!("={formula}"));
        }
    }
    Ok(worksheet)
}

/// Applies the BIFF8 XF of every cell record — including blank cells that only
/// hold formatting — to the worksheet model, and counts what was applied.
pub(super) fn apply_layout(
    worksheet: &mut Worksheet,
    layout: &SheetLayout,
    styles: &StyleTable,
) -> LayoutCounts {
    let mut counts = LayoutCounts::default();
    for (&(row, col), &xf) in &layout.cell_xfs {
        let style = styles.cell_style(xf);
        let format = styles.format_code(xf);
        if style.is_none() && format.is_none() {
            continue;
        }
        let entry = worksheet.data.entry(format!("{row},{col}")).or_default();
        if style.is_some() {
            counts.styled += 1;
            entry.style = style;
        }
        if format.is_some() {
            counts.formatted += 1;
            entry.format = format;
        }
    }
    counts
}

/// Sorted, de-duplicated row/column indices for the model's `Vec<u32>` fields.
pub(super) fn sort_dedup(values: &[u32]) -> Vec<u32> {
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    sorted
}

/// Maps a calamine `Data` cell to the model's display string + typed value.
fn calamine_cell(cell: &calamine::Data) -> (Option<String>, Option<CellValue>) {
    use calamine::Data;
    match cell {
        Data::Int(value) => (
            Some(value.to_string()),
            Some(CellValue::Number(*value as f64)),
        ),
        Data::Float(value) => (Some(value.to_string()), Some(CellValue::Number(*value))),
        Data::String(value) => (Some(value.clone()), Some(CellValue::Text(value.clone()))),
        Data::Bool(value) => (
            Some(if *value {
                "TRUE".to_string()
            } else {
                "FALSE".to_string()
            }),
            Some(CellValue::Bool(*value)),
        ),
        Data::DateTime(value) => (
            Some(value.to_string()),
            Some(CellValue::Number(value.as_f64())),
        ),
        Data::DateTimeIso(value) | Data::DurationIso(value) => {
            (Some(value.clone()), Some(CellValue::Text(value.clone())))
        }
        Data::Error(error) => (
            Some(error.to_string()),
            Some(CellValue::Error(error.to_string())),
        ),
        Data::Empty => (None, None),
    }
}
