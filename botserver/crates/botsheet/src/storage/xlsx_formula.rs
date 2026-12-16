//! Formula text helpers shared by sheet renaming and shared-formula repair
//! (#4251, #4253). Only formula tokens are touched; string literals, structured
//! references and external-workbook references are copied verbatim.

/// Renders a sheet name as Excel does inside a formula reference.
pub(crate) fn sheet_ref(name: &str) -> String {
    let simple = !name.is_empty()
        && name
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.');
    if simple {
        name.to_string()
    } else {
        format!("'{}'", name.replace('\'', "''"))
    }
}

/// Rewrites local sheet references for every `(old, new)` rename in one pass.
/// The comparison is by decoded sheet name, so quoted names and escaped
/// apostrophes work while external workbook qualifiers stay untouched.
pub(crate) fn rename_formula_sheet_refs(text: &str, renames: &[(String, String)]) -> String {
    if renames.is_empty() {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 16);
    let mut index = 0usize;
    let mut after_bracket = false;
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
            after_bracket = false;
            continue;
        }
        if ch == '[' {
            let start = index;
            index += 1;
            while index < chars.len() && chars[index] != ']' {
                index += 1;
            }
            if index < chars.len() {
                index += 1;
            }
            for &c in &chars[start..index] {
                out.push(c);
            }
            after_bracket = true;
            continue;
        }
        if ch == '\'' {
            let start = index;
            let mut probe = index + 1;
            let mut decoded = String::new();
            let mut closed = false;
            while probe < chars.len() {
                if chars[probe] == '\'' {
                    if probe + 1 < chars.len() && chars[probe + 1] == '\'' {
                        decoded.push('\'');
                        probe += 2;
                        continue;
                    }
                    closed = true;
                    break;
                }
                decoded.push(chars[probe]);
                probe += 1;
            }
            if closed && probe + 1 < chars.len() && chars[probe + 1] == '!' {
                let bang = probe + 1;
                let external = decoded.contains('[');
                if !external {
                    if let Some(new_name) = renamed_name(&decoded, renames) {
                        out.push_str(&sheet_ref(&new_name));
                        out.push('!');
                        index = bang + 1;
                        after_bracket = false;
                        continue;
                    }
                }
                for &c in &chars[start..=bang] {
                    out.push(c);
                }
                index = bang + 1;
                after_bracket = false;
                continue;
            }
            if closed {
                for &c in &chars[start..=probe] {
                    out.push(c);
                }
                index = probe + 1;
            } else {
                for &c in &chars[start..] {
                    out.push(c);
                }
                index = chars.len();
            }
            after_bracket = false;
            continue;
        }
        if is_unquoted_sheet_char(ch) {
            let start = index;
            let mut probe = index;
            while probe < chars.len() && is_unquoted_sheet_char(chars[probe]) {
                probe += 1;
            }
            if probe < chars.len() && chars[probe] == '!' && !after_bracket {
                let name: String = chars[start..probe].iter().collect();
                if let Some(new_name) = renamed_name(&name, renames) {
                    out.push_str(&sheet_ref(&new_name));
                    out.push('!');
                    index = probe + 1;
                    after_bracket = false;
                    continue;
                }
            }
            for &c in &chars[start..probe] {
                out.push(c);
            }
            index = probe;
            after_bracket = false;
            continue;
        }
        out.push(ch);
        if !ch.is_whitespace() {
            after_bracket = false;
        }
        index += 1;
    }
    out
}

fn is_unquoted_sheet_char(ch: char) -> bool {
    ch.is_alphanumeric() || matches!(ch, '_' | '.' | '\\' | '?')
}

fn renamed_name(name: &str, renames: &[(String, String)]) -> Option<String> {
    renames
        .iter()
        .find(|(old, _)| old.eq_ignore_ascii_case(name))
        .map(|(_, new)| new.clone())
}

/// Translates relative A1 references in a shared-formula expression by the
/// offset from its master cell to a follower cell.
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
            index += 1;
            while index < chars.len() && chars[index] != ']' {
                index += 1;
            }
            if index < chars.len() {
                index += 1;
            }
            for &c in &chars[start..index] {
                out.push(c);
            }
            continue;
        }
        if ch == '$' || ch.is_ascii_alphabetic() {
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

fn translate_cell_ref(
    chars: &[char],
    start: usize,
    drow: i64,
    dcol: i64,
) -> Option<(usize, String)> {
    if start > 0 {
        let previous = chars[start - 1];
        if previous.is_alphanumeric() || matches!(previous, '_' | '.' | '$') {
            return None;
        }
    }
    let mut index = start;
    let abs_col = chars.get(index) == Some(&'$');
    if abs_col {
        index += 1;
    }
    let col_start = index;
    while index < chars.len()
        && chars[index].is_ascii_alphabetic()
        && index - col_start < 3
    {
        index += 1;
    }
    if index == col_start {
        return None;
    }
    let col_name: String = chars[col_start..index].iter().collect();
    let abs_row = chars.get(index) == Some(&'$');
    if abs_row {
        index += 1;
    }
    let row_start = index;
    while index < chars.len() && chars[index].is_ascii_digit() {
        index += 1;
    }
    if index == row_start {
        return None;
    }
    if let Some(&next) = chars.get(index) {
        if next.is_alphanumeric() || matches!(next, '_' | '.' | '(') {
            return None;
        }
    }
    let row_text: String = chars[row_start..index].iter().collect();
    let row: i64 = row_text.parse().ok()?;
    if row <= 0 {
        return None;
    }
    let mut col: i64 = 0;
    for c in col_name.chars() {
        col = col * 26 + (c.to_ascii_uppercase() as i64 - 'A' as i64 + 1);
    }
    let new_col = if abs_col { col } else { col + dcol };
    let new_row = if abs_row { row } else { row + drow };
    if !(1..=16_384).contains(&new_col) || !(1..=1_048_576).contains(&new_row) {
        return None;
    }
    let mut out = String::new();
    if abs_col {
        out.push('$');
    }
    out.push_str(&column_name(new_col as u32));
    if abs_row {
        out.push('$');
    }
    out.push_str(&new_row.to_string());
    Some((index, out))
}

fn column_name(mut col: u32) -> String {
    let mut letters = Vec::new();
    while col > 0 {
        let remainder = (col - 1) % 26;
        letters.push((b'A' + remainder as u8) as char);
        col = (col - 1) / 26;
    }
    letters.reverse();
    letters.into_iter().collect()
}
