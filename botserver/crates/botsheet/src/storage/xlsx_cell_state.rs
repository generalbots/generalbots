//! Source cell-state indexing for the preserve path (#4687).
//!
//! The model cannot tell an absent cell from a blank styled cell, a numeric
//! zero, an empty string, `FALSE` or an error by looking at `Option<CellData>`
//! alone. This module classifies every scanned `<c>` element from the raw
//! worksheet XML, rejects duplicate coordinates, and resolves shared-string
//! indexes through the decoded table.

use std::collections::HashMap;

use super::xlsx_cell_scan::scan_sheet;
use super::xlsx_xml::{is_spreadsheet_ns, plain_attr, xml_unescape, XmlScanner};

/// Semantic state of one source cell coordinate.
#[derive(Debug, Clone, PartialEq)]
pub enum CellState {
    /// No `<c>` element exists at the coordinate.
    Absent,
    /// A cell element exists but carries no value, formula or inline text.
    BlankStyled {
        /// Style index (`s` attribute) when the source carried one.
        style: Option<String>,
    },
    /// A finite or non-finite numeric value (zero is a real number, not blank).
    Number(f64),
    /// A present empty string (inline `<t></t>` or a shared entry that decodes
    /// to the empty string).
    EmptyString,
    /// A non-empty text value.
    Text(String),
    /// A boolean value (`FALSE` is distinct from blank and zero).
    Bool(bool),
    /// An error value such as `#DIV/0!`.
    Error(String),
    /// A shared-string cell whose `<v>` index does not exist in the table.
    InvalidSharedIndex(usize),
    /// A formula cell with its expression and cached result, when present.
    Formula {
        expression: String,
        cached: Option<String>,
    },
}

fn child_texts(raw: &str) -> (Option<String>, Option<String>, bool, bool) {
    let mut scanner = XmlScanner::new(raw);
    let mut seen_cell = false;
    let mut formula = String::new();
    let mut has_formula = false;
    let mut value = String::new();
    let mut has_value = false;
    let mut inline = String::new();
    let mut has_inline = false;
    let mut pending: Option<(String, usize)> = None;
    while let Ok(Some(tag)) = scanner.next_tag() {
        if !seen_cell {
            if !tag.closing {
                seen_cell = true;
            }
            continue;
        }
        if !is_spreadsheet_ns(tag.ns.as_deref()) {
            continue;
        }
        if tag.closing {
            if let Some((kind, start)) = pending.take() {
                if start <= tag.start {
                    let text = xml_unescape(&raw[start..tag.start]);
                    match kind.as_str() {
                        "f" => formula.push_str(&text),
                        "v" => value.push_str(&text),
                        "t" => inline.push_str(&text),
                        _ => {}
                    }
                }
            }
            continue;
        }
        match tag.local.as_str() {
            "f" => {
                has_formula = true;
                if tag.self_closing {
                    pending = None;
                } else {
                    pending = Some(("f".to_string(), tag.end));
                }
            }
            "v" => {
                has_value = true;
                if tag.self_closing {
                    pending = None;
                } else {
                    pending = Some(("v".to_string(), tag.end));
                }
            }
            "is" => {
                has_inline = true;
            }
            "t" => {
                if !tag.self_closing {
                    pending = Some(("t".to_string(), tag.end));
                }
            }
            _ => {}
        }
    }
    let value = if has_value { Some(value) } else { None };
    (Some(formula).filter(|_| has_formula), value, has_inline, !inline.is_empty())
}

fn classify_raw(raw: &str, shared_texts: &[String]) -> CellState {
    let mut scanner = XmlScanner::new(raw);
    let mut style: Option<String> = None;
    let mut type_attr: Option<String> = None;
    if let Ok(Some(tag)) = scanner.next_tag() {
        style = plain_attr(&tag, "s").map(str::to_string);
        type_attr = plain_attr(&tag, "t").map(str::to_string);
    }
    let (formula, value, has_inline, _) = child_texts(raw);
    if let Some(expression) = formula {
        return CellState::Formula {
            expression,
            cached: value,
        };
    }
    if has_inline {
        return match inline_text(raw) {
            Some(text) if text.is_empty() => CellState::EmptyString,
            Some(text) => CellState::Text(text),
            None => CellState::EmptyString,
        };
    }
    match type_attr.as_deref() {
        Some("s") => {
            let index = value
                .as_deref()
                .and_then(|text| text.trim().parse::<usize>().ok())
                .unwrap_or(usize::MAX);
            match shared_texts.get(index) {
                Some(text) if text.is_empty() => CellState::EmptyString,
                Some(text) => CellState::Text(text.clone()),
                None => CellState::InvalidSharedIndex(index),
            }
        }
        Some("inlineStr") => match inline_text(raw) {
            Some(text) if text.is_empty() => CellState::EmptyString,
            Some(text) => CellState::Text(text),
            None => CellState::EmptyString,
        },
        Some("b") => {
            let flag = value.as_deref().is_some_and(|text| text.trim() != "0");
            CellState::Bool(flag)
        }
        Some("e") => CellState::Error(value.unwrap_or_default()),
        Some("str") => match value {
            Some(text) if text.is_empty() => CellState::EmptyString,
            Some(text) => CellState::Text(text),
            None => CellState::BlankStyled { style },
        },
        _ => match value {
            Some(text) if text.is_empty() => CellState::BlankStyled { style },
            Some(text) => match text.parse::<f64>() {
                Ok(number) => CellState::Number(number),
                Err(_) => CellState::Text(text),
            },
            None => CellState::BlankStyled { style },
        },
    }
}

fn inline_text(raw: &str) -> Option<String> {
    let mut scanner = XmlScanner::new(raw);
    let mut in_is = false;
    let mut pending: Option<usize> = None;
    let mut out = String::new();
    while let Ok(Some(tag)) = scanner.next_tag() {
        if !is_spreadsheet_ns(tag.ns.as_deref()) {
            continue;
        }
        if tag.local == "is" {
            in_is = !tag.closing && !tag.self_closing;
            continue;
        }
        if !in_is || tag.local != "t" {
            continue;
        }
        if tag.closing {
            if let Some(start) = pending.take() {
                if start <= tag.start {
                    out.push_str(&xml_unescape(&raw[start..tag.start]));
                }
            }
        } else if tag.self_closing {
            pending = None;
        } else {
            pending = Some(tag.end);
        }
    }
    Some(out)
}

/// Classifies every `<c>` coordinate in a worksheet. Duplicate coordinates are
/// refused instead of letting either copy silently win.
pub fn index_cell_states(
    xml: &str,
    shared_texts: &[String],
) -> Result<HashMap<String, CellState>, String> {
    let scan = scan_sheet(xml)?;
    let mut states = HashMap::with_capacity(scan.cells.len());
    for cell in &scan.cells {
        if states.contains_key(&cell.reference) {
            return Err(format!(
                "duplicate cell coordinate {} in worksheet",
                cell.reference
            ));
        }
        let raw = xml
            .get(cell.start..cell.end)
            .ok_or_else(|| format!("cell {} has an invalid span", cell.reference))?;
        states.insert(cell.reference.clone(), classify_raw(raw, shared_texts));
    }
    Ok(states)
}

/// State of one coordinate; `Absent` when no cell element exists.
pub fn cell_state_at(
    xml: &str,
    reference: &str,
    shared_texts: &[String],
) -> Result<CellState, String> {
    let states = index_cell_states(xml, shared_texts)?;
    Ok(states.get(reference).cloned().unwrap_or(CellState::Absent))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHEET: &str = concat!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1" s="3"/>"#,
        r#"<c r="B1"><v>0</v></c>"#,
        r#"<c r="C1" t="inlineStr"><is><t></t></is></c>"#,
        r#"<c r="D1" t="b"><v>0</v></c>"#,
        r#"<c r="E1" t="e"><v>#DIV/0!</v></c>"#,
        r#"<c r="F1" t="s"><v>0</v></c>"#,
        r#"<c r="G1" t="s"><v>9</v></c>"#,
        r#"<c r="H1"><f>B1+1</f><v>1</v></c>"#,
        r#"</row></sheetData></worksheet>"#
    );

    #[test]
    fn distinguishes_absent_blank_zero_empty_false_error_and_invalid_shared_index() {
        let shared = vec!["Mês".to_string(), String::new()];
        assert_eq!(
            cell_state_at(SHEET, "Z9", &shared).expect("state"),
            CellState::Absent
        );
        assert_eq!(
            cell_state_at(SHEET, "A1", &shared).expect("state"),
            CellState::BlankStyled {
                style: Some("3".to_string())
            }
        );
        assert_eq!(
            cell_state_at(SHEET, "B1", &shared).expect("state"),
            CellState::Number(0.0)
        );
        assert_eq!(
            cell_state_at(SHEET, "C1", &shared).expect("state"),
            CellState::EmptyString
        );
        assert_eq!(
            cell_state_at(SHEET, "D1", &shared).expect("state"),
            CellState::Bool(false)
        );
        assert_eq!(
            cell_state_at(SHEET, "E1", &shared).expect("state"),
            CellState::Error("#DIV/0!".to_string())
        );
        assert_eq!(
            cell_state_at(SHEET, "F1", &shared).expect("state"),
            CellState::Text("Mês".to_string())
        );
        assert_eq!(
            cell_state_at(SHEET, "G1", &shared).expect("state"),
            CellState::InvalidSharedIndex(9)
        );
        assert_eq!(
            cell_state_at(SHEET, "H1", &shared).expect("state"),
            CellState::Formula {
                expression: "B1+1".to_string(),
                cached: Some("1".to_string()),
            }
        );
    }

    #[test]
    fn duplicate_coordinate_is_refused() {
        let xml = concat!(
            r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
            r#"<row r="1"><c r="A1"><v>1</v></c><c r="A1"><v>2</v></c></row>"#,
            r#"</sheetData></worksheet>"#
        );
        let error = index_cell_states(xml, &[]).expect_err("duplicate must fail");
        assert!(error.contains("duplicate cell coordinate A1"), "{error}");
    }
}
