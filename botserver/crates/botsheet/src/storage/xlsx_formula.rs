//! Formula text helpers shared by sheet renaming and shared-formula repair
//! (#4251, #4253). Only formula tokens are touched; string literals, structured
//! references and external-workbook references are copied verbatim.

#[path = "xlsx_formula_translate.rs"]
mod translation;
#[path = "xlsx_formula_refs.rs"]
mod refs;

pub(crate) use translation::{formulas_equivalent, translate_formula};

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

/// Collects every decoded local worksheet name referenced as `Name!` in a
/// formula, ignoring string literals, structured references and external
/// workbook qualifiers. Chart save validation uses this to reject stale refs.
pub(crate) fn referenced_local_sheets(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut index = 0usize;
    let mut after_bracket = false;
    while index < chars.len() {
        let ch = chars[index];
        if ch == '"' {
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
            after_bracket = false;
            continue;
        }
        if ch == '[' {
            index += 1;
            while index < chars.len() && chars[index] != ']' {
                index += 1;
            }
            if index < chars.len() {
                index += 1;
            }
            after_bracket = true;
            continue;
        }
        if ch == '\'' {
            let mut probe = index + 1;
            let mut closed = false;
            while probe < chars.len() {
                if chars[probe] == '\'' {
                    if probe + 1 < chars.len() && chars[probe + 1] == '\'' {
                        probe += 2;
                        continue;
                    }
                    closed = true;
                    break;
                }
                probe += 1;
            }
            if closed && probe + 1 < chars.len() && chars[probe + 1] == '!' {
                let mut decoded = String::new();
                let mut cursor = index + 1;
                while cursor < probe {
                    if chars[cursor] == '\'' && cursor + 1 < probe && chars[cursor + 1] == '\'' {
                        decoded.push('\'');
                        cursor += 2;
                    } else {
                        decoded.push(chars[cursor]);
                        cursor += 1;
                    }
                }
                if !decoded.contains('[') {
                    out.push(decoded);
                }
                index = probe + 2;
                after_bracket = false;
                continue;
            }
            index = if closed { probe + 1 } else { chars.len() };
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
                out.push(chars[start..probe].iter().collect());
                index = probe + 1;
                after_bracket = false;
                continue;
            }
            index = probe;
            after_bracket = false;
            continue;
        }
        if !ch.is_whitespace() {
            after_bracket = false;
        }
        index += 1;
    }
    out
}

fn renamed_name(name: &str, renames: &[(String, String)]) -> Option<String> {
    renames
        .iter()
        .find(|(old, _)| old.eq_ignore_ascii_case(name))
        .map(|(_, new)| new.clone())
}
