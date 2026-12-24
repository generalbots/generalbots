//! Raw array/data-table formula scanning for the xlsx preserve guard (#4691).
//!
//! Imported worksheets do not retain array/data-table group metadata in the
//! model, so the original worksheet parts are scanned before the cell patch can
//! rewrite an anchor. This lets the guard distinguish legacy array anchors
//! (which remain editable) from dynamic spill ranges that must refuse.

use crate::types::Worksheet;

use super::xlsx_cell_guard::CellRange;
use super::xlsx_cell_scan::scan_sheet;
use super::xlsx_derived_refs::{sheet_key, RangeBox};
use super::xlsx_derived_classify::classify_formula;
use super::xlsx_workbook::SheetBinding;

#[derive(Debug, Clone)]
pub(crate) struct RawArrayRange {
    pub(crate) range: RangeBox,
    pub(crate) anchor_row: u32,
    pub(crate) anchor_col: u32,
    pub(crate) dynamic: bool,
}

pub(crate) fn raw_array_ranges(
    entries: &[(String, Vec<u8>)],
    bindings: &[SheetBinding],
    worksheets: &[Worksheet],
) -> Vec<RawArrayRange> {
    let mut ranges = Vec::new();
    for (index, binding) in bindings.iter().enumerate() {
        let Some(worksheet) = worksheets.get(index) else {
            continue;
        };
        if binding.is_new || binding.target.is_empty() {
            continue;
        }
        let Some((_, data)) = entries.iter().find(|(name, _)| name == &binding.target) else {
            continue;
        };
        let text = String::from_utf8_lossy(data);
        if !text.contains("array") && !text.contains("dataTable") {
            continue;
        }
        let Ok(scan) = scan_sheet(&text) else {
            continue;
        };
        let owner = sheet_key(worksheet, index);
        for cell in &scan.cells {
            let Some(formula) = &cell.formula else {
                continue;
            };
            let kind = formula.formula_type.as_deref().unwrap_or("");
            if !kind.eq_ignore_ascii_case("array") && !kind.eq_ignore_ascii_case("dataTable") {
                continue;
            }
            let bounds = formula.shared_ref.as_deref().and_then(CellRange::parse);
            let (min_row, max_row, min_col, max_col) = match bounds {
                Some(range) => (range.min_row, range.max_row, range.min_col, range.max_col),
                None => (cell.row, cell.row, cell.col, cell.col),
            };
            let dynamic = kind.eq_ignore_ascii_case("array")
                && classify_formula(&formula.text).is_dynamic();
            ranges.push(RawArrayRange {
                range: RangeBox {
                    sheet_key: owner.clone(),
                    min_row,
                    max_row,
                    min_col,
                    max_col,
                },
                anchor_row: cell.row,
                anchor_col: cell.col,
                dynamic,
            });
        }
    }
    ranges
}
