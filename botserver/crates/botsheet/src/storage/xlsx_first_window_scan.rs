//! Streaming worksheet scan for the first viewport (#3701).
//!
//! Stops at the first row past the requested rectangle and keeps only the cells
//! inside the column window, so work is bounded by the viewport rather than the
//! workbook. The shared-string lookup lives in `xlsx_first_window_strings.rs`.

use super::xml::{attr, local_name};
use super::{ScanStats, XlsxWindowRange, MAX_CELL_TEXT, MAX_SCAN_CELLS};
use crate::types::CellData;
use botsheet_core::engine::from_xlsx_formula;
use botsheet_core::engine::value::CellValue;
use quick_xml::events::Event;
use quick_xml::Reader;
use std::collections::HashMap;
use std::io::BufRead;

struct PendingCell {
    row: u32,
    col: u32,
    kind: String,
    value: String,
    formula: String,
    inline: String,
    text_truncated: bool,
}

impl PendingCell {
    fn new(row: u32, col: u32) -> Self {
        Self {
            row,
            col,
            kind: String::new(),
            value: String::new(),
            formula: String::new(),
            inline: String::new(),
            text_truncated: false,
        }
    }
}

pub(super) fn scan_worksheet<R: BufRead>(
    reader: R,
    range: XlsxWindowRange,
    cells: &mut HashMap<String, CellData>,
    shared_refs: &mut Vec<(String, usize)>,
    stats: &mut ScanStats,
) -> Result<(), String> {
    let mut reader = Reader::from_reader(reader);
    let mut buf = Vec::new();
    let mut current_row: Option<u32> = None;
    let mut row_cursor: u32 = 0;
    let mut col_cursor: u32 = 0;
    let mut current: Option<PendingCell> = None;
    let mut in_value = false;
    let mut in_formula = false;
    let mut in_inline = false;
    let mut in_text = false;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match local_name(e.name().as_ref()) {
                b"row" => {
                    let row0 = attr(e, b"r")
                        .and_then(|value| value.parse::<u32>().ok())
                        .map(|value| value.saturating_sub(1))
                        .unwrap_or(row_cursor);
                    row_cursor = row0.saturating_add(1);
                    col_cursor = 0;
                    current_row = Some(row0);
                    current = None;
                    if row0 > range.end_row {
                        stats.has_more_rows = true;
                        break;
                    }
                    stats.rows_examined = stats.rows_examined.saturating_add(1);
                }
                b"c" => {
                    let (row, col) = attr(e, b"r")
                        .and_then(|value| parse_cell_ref(&value))
                        .unwrap_or_else(|| (current_row.unwrap_or(0), col_cursor));
                    col_cursor = col.saturating_add(1);
                    if row > range.end_row {
                        stats.has_more_rows = true;
                    }
                    // Rows before the requested range are streamed through
                    // without consuming the viewport cell budget: a deep
                    // scroll to row 50,000 must not be charged for row 1.
                    if row >= range.start_row && row <= range.end_row {
                        stats.cells_examined = stats.cells_examined.saturating_add(1);
                        if stats.cells_examined > MAX_SCAN_CELLS {
                            stats.scan_budget_hit = true;
                            stats.stopped_row = Some(row);
                            break;
                        }
                    }
                    current = if row < range.start_row || row > range.end_row {
                        None
                    } else if col > range.end_col {
                        stats.has_more_cols = true;
                        None
                    } else {
                        let mut pending = PendingCell::new(row, col);
                        pending.kind = attr(e, b"t").unwrap_or_default();
                        Some(pending)
                    };
                    in_value = false;
                    in_formula = false;
                    in_inline = false;
                    in_text = false;
                }
                b"v" if current.is_some() => in_value = true,
                b"f" if current.is_some() => in_formula = true,
                b"is" if current.is_some() => in_inline = true,
                b"t" if in_inline => in_text = true,
                _ => {}
            },
            Ok(Event::Empty(ref e)) => {
                if local_name(e.name().as_ref()) == b"c" {
                    let (row, col) = attr(e, b"r")
                        .and_then(|value| parse_cell_ref(&value))
                        .unwrap_or_else(|| (current_row.unwrap_or(0), col_cursor));
                    col_cursor = col.saturating_add(1);
                    if row > range.end_row {
                        stats.has_more_rows = true;
                    }
                    if row >= range.start_row && row <= range.end_row {
                        stats.cells_examined = stats.cells_examined.saturating_add(1);
                        if stats.cells_examined > MAX_SCAN_CELLS {
                            stats.scan_budget_hit = true;
                            stats.stopped_row = Some(row);
                            break;
                        }
                        if col > range.end_col {
                            stats.has_more_cols = true;
                        }
                    }
                }
            }
            Ok(Event::Text(ref text)) => {
                if let Some(cell) = current.as_mut() {
                    if in_value {
                        push_limited(&mut cell.value, &text.xml10_content(), &mut cell.text_truncated);
                    } else if in_formula {
                        push_limited(
                            &mut cell.formula,
                            &text.xml10_content(),
                            &mut cell.text_truncated,
                        );
                    } else if in_text {
                        push_limited(
                            &mut cell.inline,
                            &text.xml10_content(),
                            &mut cell.text_truncated,
                        );
                    }
                }
            }
            Ok(Event::GeneralRef(ref reference)) => {
                if let Some(cell) = current.as_mut() {
                    let raw = format!("&{};", reference.as_ref());
                    if let Ok(decoded) = quick_xml::escape::unescape(&raw) {
                        if in_value {
                            push_limited(&mut cell.value, &decoded, &mut cell.text_truncated);
                        } else if in_formula {
                            push_limited(&mut cell.formula, &decoded, &mut cell.text_truncated);
                        } else if in_text {
                            push_limited(&mut cell.inline, &decoded, &mut cell.text_truncated);
                        }
                    }
                }
            }
            Ok(Event::CData(ref text)) => {
                if let Some(cell) = current.as_mut() {
                    if in_value {
                        push_limited(&mut cell.value, &text.xml10_content(), &mut cell.text_truncated);
                    } else if in_formula {
                        push_limited(
                            &mut cell.formula,
                            &text.xml10_content(),
                            &mut cell.text_truncated,
                        );
                    } else if in_text {
                        push_limited(
                            &mut cell.inline,
                            &text.xml10_content(),
                            &mut cell.text_truncated,
                        );
                    }
                }
            }
            Ok(Event::End(ref e)) => match local_name(e.name().as_ref()) {
                b"v" => in_value = false,
                b"f" => in_formula = false,
                b"t" => in_text = false,
                b"is" => in_inline = false,
                b"c" => {
                    if let Some(cell) = current.take() {
                        if cell.text_truncated {
                            stats.text_truncated = true;
                        }
                        store_cell(cell, cells, shared_refs);
                    }
                    in_value = false;
                    in_formula = false;
                    in_inline = false;
                    in_text = false;
                }
                b"row" => {
                    current_row = None;
                    current = None;
                    col_cursor = 0;
                }
                _ => {}
            },
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(e) => return Err(format!("worksheet XML is not readable: {e}")),
        }
        buf.clear();
    }
    Ok(())
}

fn store_cell(
    cell: PendingCell,
    cells: &mut HashMap<String, CellData>,
    shared_refs: &mut Vec<(String, usize)>,
) {
    let key = format!("{},{}", cell.row, cell.col);
    if cell.kind == "s" {
        if let Ok(index) = cell.value.trim().parse::<usize>() {
            cells.insert(
                key.clone(),
                CellData {
                    typed: Some(CellValue::Empty),
                    ..Default::default()
                },
            );
            shared_refs.push((key, index));
        }
        return;
    }
    let value = if cell.kind == "inlineStr" {
        cell.inline
    } else {
        cell.value
    };
    let value = if value.contains('\r') {
        botsheet_core::engine::cell_input::normalize_newlines(&value)
    } else {
        value
    };
    let typed = match cell.kind.as_str() {
        "b" => CellValue::Bool(value == "1" || value.eq_ignore_ascii_case("true")),
        "e" => CellValue::Error(value.clone()),
        "str" => CellValue::Text(value.clone()),
        _ => CellValue::parse(&value),
    };
    let formula = if cell.formula.is_empty() {
        None
    } else {
        Some(from_xlsx_formula(&format!("={}", cell.formula)))
    };
    if value.is_empty() && formula.is_none() {
        return;
    }
    cells.insert(
        key,
        CellData {
            value: if value.is_empty() {
                None
            } else {
                Some(value)
            },
            typed: Some(typed),
            formula,
            ..Default::default()
        },
    );
}

pub(super) fn push_limited(target: &mut String, text: &str, truncated: &mut bool) {
    let remaining = MAX_CELL_TEXT.saturating_sub(target.len());
    if text.len() <= remaining {
        target.push_str(text);
        return;
    }
    *truncated = true;
    let mut used = 0usize;
    for ch in text.chars() {
        let size = ch.len_utf8();
        if used + size > remaining {
            break;
        }
        target.push(ch);
        used += size;
    }
}

fn parse_cell_ref(reference: &str) -> Option<(u32, u32)> {
    let mut col: u32 = 0;
    let mut row: u32 = 0;
    let mut saw_col = false;
    let mut saw_row = false;
    for byte in reference.bytes() {
        if byte.is_ascii_alphabetic() {
            if saw_row {
                return None;
            }
            saw_col = true;
            col = col.checked_mul(26)?;
            col = col.checked_add((byte.to_ascii_uppercase() - b'A') as u32 + 1)?;
        } else if byte.is_ascii_digit() {
            saw_row = true;
            row = row.checked_mul(10)?.checked_add((byte - b'0') as u32)?;
        } else {
            return None;
        }
    }
    if !saw_col || !saw_row || col == 0 || row == 0 {
        return None;
    }
    Some((row - 1, col - 1))
}

