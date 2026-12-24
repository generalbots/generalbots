//! Structural write guards for the preserve cell patcher (#4686, #4688, #4689).
//!
//! A cell patch may only rewrite cells whose coordinate is independent of
//! structural formulas and merged ranges:
//!
//! * a non-anchor member of a merged range cannot be written individually;
//! * a follower of an array/data-table/spill range cannot be rewritten without
//!   the group plan;
//! * non-finite numeric input is refused before any bytes are produced.

use crate::types::Worksheet;

use super::xlsx_cell_scan::{parse_reference, ScannedFormula, ScannedSheet};
use super::xlsx_xml::{is_spreadsheet_ns, plain_attr, XmlScanner};

#[derive(Debug, Clone, Copy)]
pub(crate) struct CellRange {
    pub(crate) min_row: u32,
    pub(crate) max_row: u32,
    pub(crate) min_col: u32,
    pub(crate) max_col: u32,
    pub(crate) anchor_row: u32,
    pub(crate) anchor_col: u32,
}

impl CellRange {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let trimmed = text.trim();
        let (start, end) = trimmed.split_once(':').unwrap_or((trimmed, trimmed));
        let clean = |part: &str| part.chars().filter(|ch| *ch != '$').collect::<String>();
        let (row_a, col_a) = parse_reference(&clean(start))?;
        let (row_b, col_b) = parse_reference(&clean(end))?;
        Some(Self {
            min_row: row_a.min(row_b),
            max_row: row_a.max(row_b),
            min_col: col_a.min(col_b),
            max_col: col_a.max(col_b),
            anchor_row: row_a,
            anchor_col: col_a,
        })
    }

    pub(crate) fn contains(self, row: u32, col: u32) -> bool {
        row >= self.min_row && row <= self.max_row && col >= self.min_col && col <= self.max_col
    }

    pub(crate) fn is_anchor(self, row: u32, col: u32) -> bool {
        row == self.anchor_row && col == self.anchor_col
    }

    pub(crate) fn label(self) -> String {
        let start = format!(
            "{}{}",
            super::xlsx_write::get_col_letter(self.anchor_col + 1),
            self.anchor_row + 1
        );
        let end = format!(
            "{}{}",
            super::xlsx_write::get_col_letter(self.max_col + 1),
            self.max_row + 1
        );
        if start == end {
            start
        } else {
            format!("{start}:{end}")
        }
    }
}

/// Structural ranges parsed from the source worksheet and the model.
#[derive(Debug, Default, Clone)]
pub(crate) struct CellGuards {
    pub(crate) merges: Vec<CellRange>,
    pub(crate) array_ranges: Vec<CellRange>,
}

impl CellGuards {
    pub(crate) fn from_source(
        scan: &ScannedSheet,
        xml: &str,
        worksheet: &Worksheet,
    ) -> Result<Self, String> {
        let mut guards = Self::default();
        let mut scanner = XmlScanner::new(xml);
        while let Some(tag) = scanner.next_tag()? {
            if tag.closing || tag.local != "mergeCell" || !is_spreadsheet_ns(tag.ns.as_deref()) {
                continue;
            }
            if let Some(range) = plain_attr(&tag, "ref").and_then(CellRange::parse) {
                guards.merges.push(range);
            }
        }
        for cell in &scan.cells {
            let Some(formula) = &cell.formula else {
                continue;
            };
            if !is_group_range_formula(formula) {
                continue;
            }
            if let Some(range) = formula.shared_ref.as_deref().and_then(CellRange::parse) {
                guards.array_ranges.push(range);
            }
        }
        for array in worksheet.array_formulas.iter().flatten() {
            guards.array_ranges.push(CellRange {
                min_row: array.start_row.min(array.end_row),
                max_row: array.start_row.max(array.end_row),
                min_col: array.start_col.min(array.end_col),
                max_col: array.start_col.max(array.end_col),
                anchor_row: array.start_row,
                anchor_col: array.start_col,
            });
        }
        Ok(guards)
    }

    /// Refuses rewriting an existing non-anchor merged member or array/spill
    /// follower.
    pub(crate) fn check_rewrite(&self, reference: &str, row: u32, col: u32) -> Result<(), String> {
        for merge in &self.merges {
            if merge.contains(row, col) && !merge.is_anchor(row, col) {
                return Err(format!(
                    "cell {reference} is a non-anchor member of merged range {}; edit the anchor cell instead",
                    merge.label()
                ));
            }
        }
        for range in &self.array_ranges {
            if range.contains(row, col) && !range.is_anchor(row, col) {
                return Err(format!(
                    "cell {reference} is a follower of array or spill range {}; a member cannot be rewritten individually without a group plan",
                    range.label()
                ));
            }
        }
        Ok(())
    }

    /// Refuses inserting a new cell inside a merged range or derived formula
    /// range.
    pub(crate) fn check_insert(&self, reference: &str, row: u32, col: u32) -> Result<(), String> {
        for merge in &self.merges {
            if merge.contains(row, col) {
                return Err(format!(
                    "cannot insert cell {reference} inside merged range {}",
                    merge.label()
                ));
            }
        }
        for range in &self.array_ranges {
            if range.contains(row, col) && !range.is_anchor(row, col) {
                return Err(format!(
                    "cannot insert cell {reference} as a follower of array or spill range {}",
                    range.label()
                ));
            }
        }
        Ok(())
    }
}

fn is_group_range_formula(formula: &ScannedFormula) -> bool {
    formula
        .formula_type
        .as_deref()
        .is_some_and(|kind| {
            kind.eq_ignore_ascii_case("array") || kind.eq_ignore_ascii_case("dataTable")
        })
}

/// Rejects a numeric value that cannot be represented in SpreadsheetML.
pub(crate) fn validate_number(reference: &str, number: f64) -> Result<(), String> {
    if !number.is_finite() {
        return Err(format!(
            "cell {reference}: non-finite number cannot be written to xlsx"
        ));
    }
    if number.abs() > 1.0e308 {
        return Err(format!(
            "cell {reference}: number is outside the xlsx representation range"
        ));
    }
    Ok(())
}

/// True when a raw display string is an identifier like `0017` that must stay
/// text instead of being silently converted to the number 17.
pub fn looks_like_text_identifier(value: &str) -> bool {
    let trimmed = value.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() < 2 || bytes[0] != b'0' {
        return false;
    }
    bytes[1..].iter().all(u8::is_ascii_digit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn sheet(xml: &str) -> (ScannedSheet, Worksheet) {
        let scan = super::super::xlsx_cell_scan::scan_sheet(xml).expect("scan");
        let mut worksheet = Worksheet::default();
        worksheet.name = "Sheet1".to_string();
        worksheet.data = HashMap::new();
        (scan, worksheet)
    }

    #[test]
    fn merged_follower_is_refused_but_anchor_is_allowed() {
        let xml = concat!(
            r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
            r#"<row r="1"><c r="A1"><v>1</v></c><c r="B1"/></row>"#,
            r#"</sheetData><mergeCells count="1"><mergeCell ref="A1:B1"/></mergeCells></worksheet>"#
        );
        let (scan, worksheet) = sheet(xml);
        let guards = CellGuards::from_source(&scan, xml, &worksheet).expect("guards");
        assert!(guards.check_rewrite("A1", 0, 0).is_ok());
        let error = guards.check_rewrite("B1", 0, 1).expect_err("follower refused");
        assert!(error.contains("non-anchor member of merged range A1:B1"), "{error}");
        let insert = guards.check_insert("B1", 0, 1).expect_err("insert refused");
        assert!(insert.contains("inside merged range A1:B1"), "{insert}");
    }

    #[test]
    fn array_and_spill_follower_is_refused_without_blocking_the_anchor() {
        let xml = concat!(
            r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
            r#"<row r="1"><c r="A1"><f t="array" ref="A1:A3">A2+1</f><v>2</v></c></row>"#,
            r#"<row r="2"><c r="A2"><v>3</v></c></row>"#,
            r#"<row r="3"><c r="A3"><v>4</v></c></row>"#,
            r#"</sheetData></worksheet>"#
        );
        let (scan, worksheet) = sheet(xml);
        let guards = CellGuards::from_source(&scan, xml, &worksheet).expect("guards");
        assert!(guards.check_rewrite("A1", 0, 0).is_ok());
        let error = guards.check_rewrite("A2", 1, 0).expect_err("follower refused");
        assert!(error.contains("follower of array or spill range A1:A3"), "{error}");
        assert!(guards.check_insert("A3", 2, 0).is_err());
    }

    #[test]
    fn text_identifier_and_nonfinite_numbers_are_classified() {
        assert!(looks_like_text_identifier("0017"));
        assert!(!looks_like_text_identifier("0"));
        assert!(!looks_like_text_identifier("10"));
        assert!(!looks_like_text_identifier("0007.5"));
        assert!(validate_number("B2", 9.0).is_ok());
        assert!(validate_number("B2", f64::NAN).is_err());
        assert!(validate_number("B2", f64::INFINITY).is_err());
    }
}
