//! Relative-reference translation for formula-bearing rectangular paste (#4836).
//!
//! Only the copied formula keeps its `=` prefix; string literals, quoted sheet
//! names, structured references and function names are left untouched. Mixed
//! `$` anchors translate per component, and out-of-grid results clamp instead
//! of producing an invalid address.

use crate::paste_plan::{MAX_GRID_COLS, MAX_GRID_ROWS};

struct RefMatch {
    end: usize,
    col: u32,
    row: u32,
    col_absolute: bool,
    row_absolute: bool,
}

fn skip_quoted(text: &str, start: usize, quote: u8) -> usize {
    let bytes = text.as_bytes();
    let mut index = start + 1;
    while index < bytes.len() {
        if bytes[index] == quote {
            if index + 1 < bytes.len() && bytes[index + 1] == quote {
                index += 2;
                continue;
            }
            return index + 1;
        }
        index += 1;
    }
    bytes.len()
}

fn skip_brackets(text: &str, start: usize) -> usize {
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut index = start;
    while index < bytes.len() {
        match bytes[index] {
            b'[' => depth += 1,
            b']' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return index + 1;
                }
            }
            _ => {}
        }
        index += 1;
    }
    bytes.len()
}

fn col_from_letters(bytes: &[u8]) -> Option<u32> {
    if bytes.is_empty() || bytes.len() > 3 {
        return None;
    }
    let mut col = 0u32;
    for byte in bytes {
        let upper = byte.to_ascii_uppercase();
        if !upper.is_ascii_uppercase() {
            return None;
        }
        col = col
            .checked_mul(26)?
            .checked_add(u32::from(upper - b'A') + 1)?;
    }
    let index = col.checked_sub(1)?;
    (index < MAX_GRID_COLS).then_some(index)
}

fn col_name(index: u32) -> String {
    let mut out = String::new();
    let mut value = index + 1;
    while value > 0 {
        let rem = (value - 1) % 26;
        out.insert(0, (b'A' + rem as u8) as char);
        value = (value - 1) / 26;
    }
    out
}

fn parse_reference(text: &str, start: usize) -> Option<RefMatch> {
    let bytes = text.as_bytes();
    if start >= bytes.len() {
        return None;
    }
    let prev_ok = start == 0
        || !(bytes[start - 1].is_ascii_alphanumeric()
            || matches!(bytes[start - 1], b'_' | b'.' | b'$'));
    if !prev_ok {
        return None;
    }
    let mut index = start;
    let col_absolute = bytes.get(index) == Some(&b'$');
    if col_absolute {
        index += 1;
    }
    let col_start = index;
    while index < bytes.len() && bytes[index].is_ascii_alphabetic() {
        index += 1;
    }
    let col_end = index;
    let col = col_from_letters(&bytes[col_start..col_end])?;
    let row_absolute = bytes.get(index) == Some(&b'$');
    if row_absolute {
        index += 1;
    }
    let row_start = index;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
    }
    let row_end = index;
    if row_end == row_start || row_end - row_start > 7 {
        return None;
    }
    let row_digits = std::str::from_utf8(&bytes[row_start..row_end]).ok()?;
    let row_one_based = row_digits.parse::<u32>().ok()?;
    let row = row_one_based.checked_sub(1)?;
    if row >= MAX_GRID_ROWS {
        return None;
    }
    let next_ok = bytes.get(index).is_none_or(|next| {
        !(next.is_ascii_alphanumeric()
            || matches!(*next, b'_' | b'.' | b'(' | b'!' | b'$'))
    });
    if !next_ok {
        return None;
    }
    Some(RefMatch {
        end: index,
        col,
        row,
        col_absolute,
        row_absolute,
    })
}

fn render_reference(reference: &RefMatch, dr: i64, dc: i64) -> String {
    let col = if reference.col_absolute {
        reference.col
    } else {
        (i64::from(reference.col) + dc).clamp(0, i64::from(MAX_GRID_COLS - 1)) as u32
    };
    let row = if reference.row_absolute {
        reference.row
    } else {
        (i64::from(reference.row) + dr).clamp(0, i64::from(MAX_GRID_ROWS - 1)) as u32
    };
    let mut out = String::new();
    if reference.col_absolute {
        out.push('$');
    }
    out.push_str(&col_name(col));
    if reference.row_absolute {
        out.push('$');
    }
    out.push_str(&(row + 1).to_string());
    out
}

/// Translates relative A1 references in a formula by `(dr, dc)`.
pub fn translate_formula(formula: &str, dr: i64, dc: i64) -> String {
    if dr == 0 && dc == 0 {
        return formula.to_string();
    }
    let Some(body) = formula.strip_prefix('=') else {
        return formula.to_string();
    };
    let bytes = body.as_bytes();
    let mut out = String::with_capacity(formula.len() + 8);
    out.push('=');
    let mut cursor = 0usize;
    let mut index = 0usize;
    while index < bytes.len() {
        match bytes[index] {
            b'"' => {
                index = skip_quoted(body, index, b'"');
                continue;
            }
            b'\'' => {
                index = skip_quoted(body, index, b'\'');
                continue;
            }
            b'[' => {
                index = skip_brackets(body, index);
                continue;
            }
            _ => {}
        }
        if let Some(reference) = parse_reference(body, index) {
            let rendered = render_reference(&reference, dr, dc);
            out.push_str(&body[cursor..index]);
            out.push_str(&rendered);
            cursor = reference.end;
            index = reference.end;
            continue;
        }
        index += 1;
    }
    out.push_str(&body[cursor..]);
    out
}
