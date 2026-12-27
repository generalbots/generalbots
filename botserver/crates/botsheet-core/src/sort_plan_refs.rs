//! Token-based formula rewrites for the shared row-sort planner (#4835).
//!
//! Pure Rust with no crate dependencies so the native server and the WASM
//! leaf crate compile the same scanner. Formula strings, quoted sheet names
//! and `$` anchors are preserved; every token is rewritten at most once.

use std::collections::HashMap;

use super::sort_plan::{SortPlanRequest, SortRefusal};

/// Translates relative local row references by `dr`, preserving absolute rows,
/// sheet-qualified references, quoted sheet names and string literals.
pub fn translate_moving_formula(formula: &str, dr: i64) -> String {
    if dr == 0 {
        return formula.to_string();
    }
    let Some(body) = formula.strip_prefix('=') else {
        return formula.to_string();
    };
    let mut out = String::with_capacity(formula.len());
    out.push('=');
    let mut cursor = 0usize;
    let mut index = 0usize;
    while index < body.len() {
        if body.as_bytes()[index] == b'"' {
            index = skip_string(body, index);
            continue;
        }
        if let Some(token) = read_reference_token(body, index) {
            if !token.has_explicit_sheet {
                for part in token.parts() {
                    if part.row_absolute {
                        continue;
                    }
                    let new_row = (i64::from(part.row) + dr).max(0) as u32;
                    out.push_str(&body[cursor..part.row_digits_start]);
                    out.push_str(&(new_row + 1).to_string());
                    cursor = part.row_digits_end;
                }
            }
            index = token.end;
            continue;
        }
        index += next_char_len(body, index);
    }
    out.push_str(&body[cursor..]);
    out
}

/// Rewrites external single-cell references to follow moved records. Ranges
/// covering the whole permutation stay unchanged; partially overlapping ranges
/// are refused before anything is committed.
pub fn rewrite_external_formula(
    formula: &str,
    current_sheet: &str,
    request: &SortPlanRequest,
    destination_by_source: &HashMap<u32, u32>,
) -> Result<String, SortRefusal> {
    let Some(body) = formula.strip_prefix('=') else {
        return Ok(formula.to_string());
    };
    let mut out = String::with_capacity(formula.len());
    out.push('=');
    let mut cursor = 0usize;
    let mut index = 0usize;
    while index < body.len() {
        if body.as_bytes()[index] == b'"' {
            index = skip_string(body, index);
            continue;
        }
        if let Some(token) = read_reference_token(body, index) {
            let targets_sorted_sheet = match token.sheet_name.as_deref() {
                Some(name) => name.eq_ignore_ascii_case(request.sheet_name.as_str()),
                None => current_sheet.eq_ignore_ascii_case(request.sheet_name.as_str()),
            };
            if targets_sorted_sheet {
                let parts = token.parts();
                if parts.len() == 1 {
                    let part = parts[0];
                    if part.col >= request.start_col
                        && part.col <= request.end_col
                        && part.row >= request.start_row
                        && part.row <= request.end_row
                    {
                        if let Some(dest_row) = destination_by_source.get(&part.row) {
                            if *dest_row != part.row {
                                out.push_str(&body[cursor..part.row_digits_start]);
                                out.push_str(&(*dest_row + 1).to_string());
                                cursor = part.row_digits_end;
                            }
                        }
                    }
                } else if parts.len() == 2 {
                    let first = parts[0];
                    let second = parts[1];
                    let row_low = first.row.min(second.row);
                    let row_high = first.row.max(second.row);
                    let col_low = first.col.min(second.col);
                    let col_high = first.col.max(second.col);
                    let overlaps_columns =
                        col_low <= request.end_col && col_high >= request.start_col;
                    let overlaps_rows = row_low <= request.end_row && row_high >= request.start_row;
                    if overlaps_columns && overlaps_rows {
                        let covers_permutation =
                            row_low <= request.start_row && row_high >= request.end_row;
                        if !covers_permutation {
                            return Err(SortRefusal::PartialRange(token.raw.to_string()));
                        }
                    }
                }
            }
            index = token.end;
            continue;
        }
        index += next_char_len(body, index);
    }
    out.push_str(&body[cursor..]);
    Ok(out)
}

fn skip_string(text: &str, start: usize) -> usize {
    let bytes = text.as_bytes();
    let mut index = start + 1;
    while index < bytes.len() {
        if bytes[index] == b'"' {
            if index + 1 < bytes.len() && bytes[index + 1] == b'"' {
                index += 2;
                continue;
            }
            return index + 1;
        }
        index += next_char_len(text, index);
    }
    bytes.len()
}

fn next_char_len(text: &str, index: usize) -> usize {
    text[index..]
        .chars()
        .next()
        .map(char::len_utf8)
        .unwrap_or(1)
}

#[derive(Clone, Debug)]
struct CellPart {
    col: u32,
    row: u32,
    row_absolute: bool,
    row_digits_start: usize,
    row_digits_end: usize,
    end: usize,
}

struct RefToken<'a> {
    end: usize,
    raw: &'a str,
    has_explicit_sheet: bool,
    sheet_name: Option<String>,
    first: CellPart,
    second: Option<CellPart>,
}

impl<'a> RefToken<'a> {
    fn parts(&self) -> Vec<&CellPart> {
        let mut parts = vec![&self.first];
        if let Some(second) = &self.second {
            parts.push(second);
        }
        parts
    }
}

fn read_reference_token(text: &str, start: usize) -> Option<RefToken<'_>> {
    let bytes = text.as_bytes();
    if start >= bytes.len() {
        return None;
    }
    let (sheet_name, cell_start) = if bytes[start] == b'\'' {
        let mut index = start + 1;
        let mut closed = false;
        while index < bytes.len() {
            if bytes[index] == b'\'' {
                if index + 1 < bytes.len() && bytes[index + 1] == b'\'' {
                    index += 2;
                    continue;
                }
                index += 1;
                closed = true;
                break;
            }
            index += next_char_len(text, index);
        }
        if !closed || index >= bytes.len() || bytes[index] != b'!' {
            return None;
        }
        let raw_name = &text[start + 1..index - 1];
        let decoded = raw_name.replace("''", "'");
        (Some(decoded), index + 1)
    } else if bytes[start].is_ascii_alphabetic() || bytes[start] == b'_' {
        let mut index = start;
        while index < bytes.len()
            && (bytes[index].is_ascii_alphanumeric() || bytes[index] == b'_' || bytes[index] == b'.')
        {
            index += 1;
        }
        if index < bytes.len() && bytes[index] == b'!' {
            (Some(text[start..index].to_string()), index + 1)
        } else {
            (None, start)
        }
    } else {
        (None, start)
    };

    let first = read_cell_part(text, cell_start)?;
    let mut end = first.end;
    let mut second = None;
    if end < bytes.len() && bytes[end] == b':' {
        if let Some(part) = read_cell_part(text, end + 1) {
            end = part.end;
            second = Some(part);
        }
    }
    let has_explicit_sheet = sheet_name.is_some();
    Some(RefToken {
        end,
        raw: &text[start..end],
        has_explicit_sheet,
        sheet_name,
        first,
        second,
    })
}

fn read_cell_part(text: &str, start: usize) -> Option<CellPart> {
    let bytes = text.as_bytes();
    let mut index = start;
    if index >= bytes.len() {
        return None;
    }
    if bytes[index] == b'$' {
        index += 1;
    }
    let col_start = index;
    while index < bytes.len() && bytes[index].is_ascii_alphabetic() {
        index += 1;
    }
    let col_end = index;
    if col_end == col_start || col_end - col_start > 3 {
        return None;
    }
    let row_absolute = if index < bytes.len() && bytes[index] == b'$' {
        index += 1;
        true
    } else {
        false
    };
    let row_digits_start = index;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
    }
    let row_digits_end = index;
    if row_digits_end == row_digits_start {
        return None;
    }
    if index < bytes.len()
        && (bytes[index].is_ascii_alphanumeric() || bytes[index] == b'_' || bytes[index] == b'$')
    {
        return None;
    }
    if index < bytes.len() && bytes[index] == b'(' {
        return None;
    }
    let col = col_index(&text[col_start..col_end])?;
    let row = text[row_digits_start..row_digits_end]
        .parse::<u32>()
        .ok()?
        .checked_sub(1)?;
    Some(CellPart {
        col,
        row,
        row_absolute,
        row_digits_start,
        row_digits_end,
        end: row_digits_end,
    })
}

fn col_index(name: &str) -> Option<u32> {
    let mut col: u32 = 0;
    for ch in name.chars() {
        let upper = ch.to_ascii_uppercase();
        if !upper.is_ascii_uppercase() {
            return None;
        }
        col = col
            .checked_mul(26)?
            .checked_add(upper as u32 - 'A' as u32 + 1)?;
    }
    col.checked_sub(1)
}
