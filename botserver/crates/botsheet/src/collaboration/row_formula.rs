//! Pure row-shift helpers for formulas and cell references (#3705).

use super::super::super::anchors::StructuralOp;
use botsheet_core::formulas::MAX_ROW_INDEX;

pub(super) fn map_row(row: u32, op: StructuralOp, at: u32, count: u32) -> Option<u32> {
    let next = match op {
        StructuralOp::Insert => {
            if row >= at {
                row.checked_add(count)?
            } else {
                row
            }
        }
        StructuralOp::Delete => {
            let end = at.saturating_add(count);
            if row >= at && row < end {
                return None;
            }
            if row >= end {
                row - count
            } else {
                row
            }
        }
    };
    (next <= MAX_ROW_INDEX).then_some(next)
}

pub(super) fn shift_range(range: (u32, u32), op: StructuralOp, at: u32, count: u32) -> Option<(u32, u32)> {
    let (a, b) = range;
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    let mapped = match op {
        StructuralOp::Insert => (
            if lo >= at { lo.checked_add(count)? } else { lo },
            if hi >= at { hi.checked_add(count)? } else { hi },
        ),
        StructuralOp::Delete => {
            let end = at.saturating_add(count);
            if hi < at {
                (lo, hi)
            } else if lo >= end {
                (lo - count, hi - count)
            } else if lo >= at && hi < end {
                return None;
            } else if lo < at && hi >= end {
                (lo, hi - count)
            } else if lo < at {
                (lo, at.checked_sub(1)?)
            } else {
                (at, hi - count)
            }
        }
    };
    if mapped.0 > MAX_ROW_INDEX || mapped.1 > MAX_ROW_INDEX {
        return None;
    }
    Some(if a <= b { mapped } else { (mapped.1, mapped.0) })
}


pub(super) fn shift_refs(
    text: &str,
    target: &str,
    current: &str,
    op: StructuralOp,
    at: u32,
    count: u32,
    formula: bool,
) -> String {
    if formula && !text.starts_with('=') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len() + 8);
    let mut cursor = 0usize;
    let mut index = 0usize;
    let bytes = text.as_bytes();
    while index < text.len() {
        if bytes[index] == b'"' {
            index = skip_string(text, index);
            continue;
        }
        if bytes[index] == b'[' {
            let mut depth = 0usize;
            while index < text.len() {
                match bytes[index] {
                    b'[' => depth += 1,
                    b']' => {
                        depth = depth.saturating_sub(1);
                        index += 1;
                        if depth == 0 {
                            break;
                        }
                        continue;
                    }
                    _ => {}
                }
                index += 1;
            }
            continue;
        }
        if let Some(token) = read_reference_token(text, index) {
            let applies = token
                .sheet
                .as_deref()
                .map_or_else(|| current.eq_ignore_ascii_case(target), |s| s.eq_ignore_ascii_case(target));
            if applies {
                let mapped = match token.second {
                    Some(second) => shift_range((token.first.row, second.row), op, at, count)
                        .map(|(a, b)| (Some(a), Some(b))),
                    None => map_row(token.first.row, op, at, count).map(|r| (Some(r), None)),
                };
                match mapped {
                    Some((Some(first_row), second_row)) => {
                        out.push_str(&text[cursor..token.first.row_start]);
                        out.push_str(&(first_row + 1).to_string());
                        cursor = token.first.row_end;
                        if let (Some(second), Some(row)) = (token.second, second_row) {
                            out.push_str(&text[cursor..second.row_start]);
                            out.push_str(&(row + 1).to_string());
                            cursor = second.row_end;
                        }
                    }
                    _ => {
                        out.push_str(&text[cursor..index]);
                        out.push_str("#REF!");
                        cursor = token.end;
                    }
                }
            }
            index = token.end;
            continue;
        }
        index += text[index..].chars().next().map_or(1, char::len_utf8);
    }
    out.push_str(&text[cursor..]);
    out
}

#[derive(Clone, Copy)]
struct CellPart {
    row: u32,
    row_start: usize,
    row_end: usize,
    end: usize,
}

struct RefToken {
    end: usize,
    sheet: Option<String>,
    first: CellPart,
    second: Option<CellPart>,
}

fn skip_string(text: &str, start: usize) -> usize {
    let bytes = text.as_bytes();
    let mut i = start + 1;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'"' {
                i += 2;
                continue;
            }
            return i + 1;
        }
        i += 1;
    }
    bytes.len()
}

fn col_index(text: &str) -> Option<u32> {
    let mut col = 0u32;
    if text.is_empty() || text.len() > 3 {
        return None;
    }
    for byte in text.bytes() {
        let upper = byte.to_ascii_uppercase();
        if !upper.is_ascii_uppercase() {
            return None;
        }
        col = col.checked_mul(26)?.checked_add(u32::from(upper - b'A' + 1))?;
    }
    col.checked_sub(1)
}

fn read_cell_part(text: &str, start: usize) -> Option<CellPart> {
    let bytes = text.as_bytes();
    if start >= bytes.len() {
        return None;
    }
    let mut i = start;
    if bytes[i] == b'$' {
        i += 1;
    }
    let col_start = i;
    while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
        i += 1;
    }
    if i == col_start || i - col_start > 3 {
        return None;
    }
    col_index(&text[col_start..i])?;
    if i < bytes.len() && bytes[i] == b'$' {
        i += 1;
    }
    let row_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == row_start {
        return None;
    }
    if i < bytes.len() {
        let next = bytes[i];
        if next.is_ascii_alphanumeric() || next == b'_' || next == b'$' || next == b'(' {
            return None;
        }
    }
    let row = text[row_start..i].parse::<u32>().ok()?.checked_sub(1)?;
    if row > MAX_ROW_INDEX {
        return None;
    }
    Some(CellPart { row, row_start, row_end: i, end: i })
}

fn read_reference_token(text: &str, start: usize) -> Option<RefToken> {
    let bytes = text.as_bytes();
    if start >= bytes.len() {
        return None;
    }
    let mut sheet = None;
    let mut cell_start = start;
    if bytes[start] == b'\'' {
        let mut q = start + 1;
        let mut closed = false;
        while q < bytes.len() {
            if bytes[q] == b'\'' {
                if q + 1 < bytes.len() && bytes[q + 1] == b'\'' {
                    q += 2;
                    continue;
                }
                q += 1;
                closed = true;
                break;
            }
            q += 1;
        }
        if !closed || q >= bytes.len() || bytes[q] != b'!' {
            return None;
        }
        sheet = Some(text[start + 1..q - 1].replace("''", "'"));
        cell_start = q + 1;
    } else if bytes[start].is_ascii_alphabetic() || bytes[start] == b'_' {
        let mut u = start;
        while u < bytes.len() {
            let b = bytes[u];
            if b.is_ascii_alphanumeric() || b == b'_' || b == b'.' {
                u += 1;
            } else {
                break;
            }
        }
        if u < bytes.len() && bytes[u] == b'!' {
            sheet = Some(text[start..u].to_string());
            cell_start = u + 1;
        }
    }
    let first = read_cell_part(text, cell_start)?;
    let mut end = first.end;
    let mut second = None;
    if end < bytes.len() && bytes[end] == b':' {
        if let Some(candidate) = read_cell_part(text, end + 1) {
            end = candidate.end;
            second = Some(candidate);
        }
    }
    Some(RefToken { end, sheet, first, second })
}
