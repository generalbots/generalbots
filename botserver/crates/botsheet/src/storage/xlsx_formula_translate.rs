//! Shared-formula reference translation for #4253.
//!
//! `translate_formula` moves relative A1 references by the master/follower
//! offset without touching string literals, quoted sheet names, structured
//! references, external-workbook markers or named ranges. Reference parsing and
//! rendering helpers live in `xlsx_formula_refs`.

use super::refs::{
    is_sheet_char, translate_cell_range, translate_cell_ref, translate_whole_columns,
    translate_whole_rows, unquoted_sheet_end,
};

/// True when two formula expressions denote the same text for change
/// detection. A leading `=` and whitespace outside string/quoted-sheet
/// literals are ignored so importer/renderer spacing cannot mark an untouched
/// shared-formula member as edited.
pub(crate) fn formulas_equivalent(left: &str, right: &str) -> bool {
    formula_key(left) == formula_key(right)
}

fn formula_key(text: &str) -> String {
    let trimmed = text.trim();
    let body = trimmed.strip_prefix('=').unwrap_or(trimmed);
    let mut out = String::with_capacity(body.len());
    let mut chars = body.chars().peekable();
    let mut in_string = false;
    let mut in_sheet = false;
    while let Some(ch) = chars.next() {
        if in_string {
            out.push(ch);
            if ch == '"' {
                if let Some(next) = chars.peek().copied() {
                    if next == '"' && chars.next().is_some() {
                        out.push(next);
                    } else {
                        in_string = false;
                    }
                } else {
                    in_string = false;
                }
            }
            continue;
        }
        if in_sheet {
            out.push(ch);
            if ch == '\'' {
                if let Some(next) = chars.peek().copied() {
                    if next == '\'' && chars.next().is_some() {
                        out.push(next);
                    } else {
                        in_sheet = false;
                    }
                } else {
                    in_sheet = false;
                }
            }
            continue;
        }
        match ch {
            '"' => {
                in_string = true;
                out.push(ch);
            }
            '\'' => {
                in_sheet = true;
                out.push(ch);
            }
            c if c.is_whitespace() => {}
            c => out.push(c),
        }
    }
    out
}

/// Translates relative references in a shared-formula expression by the
/// master-to-follower offset.
pub(crate) fn translate_formula(text: &str, drow: i64, dcol: i64) -> String {
    if drow == 0 && dcol == 0 {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 8);
    let mut index = 0usize;
    while index < chars.len() {
        let ch = chars[index];
        if ch == '"' {
            let start = index;
            index += 1;
            while index < chars.len() {
                if chars[index] == '"' {
                    if index + 1 < chars.len() && chars[index + 1] == '"' {
                        index += 2;
                        continue;
                    }
                    index += 1;
                    break;
                }
                index += 1;
            }
            for &c in &chars[start..index] {
                out.push(c);
            }
            continue;
        }
        if ch == '\'' {
            let start = index;
            index += 1;
            while index < chars.len() {
                if chars[index] == '\'' {
                    if index + 1 < chars.len() && chars[index + 1] == '\'' {
                        index += 2;
                        continue;
                    }
                    index += 1;
                    break;
                }
                index += 1;
            }
            for &c in &chars[start..index] {
                out.push(c);
            }
            continue;
        }
        if ch == '[' {
            let start = index;
            let mut depth = 0usize;
            while index < chars.len() {
                if chars[index] == '[' {
                    depth += 1;
                } else if chars[index] == ']' {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        index += 1;
                        break;
                    }
                }
                index += 1;
            }
            for &c in &chars[start..index] {
                out.push(c);
            }
            continue;
        }
        if is_sheet_char(ch) {
            if let Some(end) = unquoted_sheet_end(&chars, index) {
                for &c in &chars[index..end] {
                    out.push(c);
                }
                index = end;
                continue;
            }
        }
        if ch == '$' || ch.is_ascii_alphabetic() {
            if let Some((end, translated)) = translate_whole_columns(&chars, index, dcol) {
                out.push_str(&translated);
                index = end;
                continue;
            }
        }
        if ch == '$' || ch.is_ascii_digit() {
            if let Some((end, translated)) = translate_whole_rows(&chars, index, drow) {
                out.push_str(&translated);
                index = end;
                continue;
            }
        }
        if ch == '$' || ch.is_ascii_alphabetic() {
            if let Some((end, translated)) = translate_cell_range(&chars, index, drow, dcol) {
                out.push_str(&translated);
                index = end;
                continue;
            }
            if let Some((end, translated)) = translate_cell_ref(&chars, index, drow, dcol) {
                out.push_str(&translated);
                index = end;
                continue;
            }
        }
        out.push(ch);
        index += 1;
    }
    out
}
