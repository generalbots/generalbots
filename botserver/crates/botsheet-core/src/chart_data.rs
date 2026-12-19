//! Chart series resolution for workbooks loaded from storage.
//!
//! The chart objects persisted next to a workbook keep the values that were
//! resolved when the package was imported. A package whose formulas had no
//! cached result therefore stored charts with empty `data`/`labels`, and the
//! grid drew 300x180 empty rooms (#2152). After the workbook is recalculated
//! the series are resolved again from the stored range references while their
//! names, source-sheet references and definition bindings are preserved (#4214).
#[path = "chart_data_refresh.rs"]
mod chart_data_refresh;
pub use self::chart_data_refresh::refresh_chart_data;

/// Guards against a pathological `data_range` string.
const MAX_RANGE_TOKENS: usize = 64;
/// Splits a stored range spec into individual range tokens.
///
/// Accepts both comma-separated references (`'A'!$B$2:$B$5,'A'!$D$2:$D$5`) and
/// the legacy concatenated form (`'Monthly'!$B$5:$B$28'Monthly'!$E$5:$E$28`).
pub fn split_range_tokens(spec: &str) -> Vec<String> {
    let chars: Vec<char> = spec.trim().chars().collect();
    let mut tokens = Vec::new();
    let mut start = 0usize;
    let mut index = 0usize;
    let mut in_quotes = false;
    while index < chars.len() && tokens.len() < MAX_RANGE_TOKENS {
        let ch = chars[index];
        if ch == '\'' {
            if in_quotes && index + 1 < chars.len() && chars[index + 1] == '\'' {
                index += 2;
                continue;
            }
            if !in_quotes && index > start {
                let previous: String = chars[start..index].iter().collect();
                let trimmed = previous.trim();
                if !trimmed.is_empty() && !trimmed.ends_with('!') && trimmed.contains(':') {
                    tokens.push(trimmed.to_string());
                    start = index;
                }
            }
            in_quotes = !in_quotes;
        } else if ch == ',' && !in_quotes {
            let token: String = chars[start..index].iter().collect();
            if !token.trim().is_empty() {
                tokens.push(token.trim().to_string());
            }
            start = index + 1;
        }
        index += 1;
    }
    if start < chars.len() {
        let token: String = chars[start..].iter().collect();
        if !token.trim().is_empty() {
            tokens.push(token.trim().to_string());
        }
    }
    tokens
}
/// `'Monthly'!$B$5:$B$28` → (`Monthly`, 4, 1, 27, 1); indices are 0-based.
pub fn parse_range_token(token: &str) -> Option<(String, u32, u32, u32, u32)> {
    let trimmed = token.trim();
    let (sheet, rest) = if let Some(after_quote) = trimmed.strip_prefix('\'') {
        let chars: Vec<char> = after_quote.chars().collect();
        let mut name = String::new();
        let mut i = 0usize;
        let mut closed = None;
        while i < chars.len() {
            if chars[i] == '\'' {
                if i + 1 < chars.len() && chars[i + 1] == '\'' {
                    name.push('\'');
                    i += 2;
                    continue;
                }
                closed = Some(i);
                break;
            }
            name.push(chars[i]);
            i += 1;
        }
        let close = closed?;
        let tail: String = chars[close + 1..].iter().collect();
        let rest = tail.trim_start().strip_prefix('!')?;
        (name, rest.to_string())
    } else {
        match trimmed.rsplit_once('!') {
            Some((sheet, rest)) => (sheet.trim().to_string(), rest.to_string()),
            None => (String::new(), trimmed.to_string()),
        }
    };
    let cleaned = rest.replace('$', "");
    let (first, last) = match cleaned.split_once(':') {
        Some((first, last)) => (first.to_string(), last.to_string()),
        None => (cleaned.clone(), cleaned),
    };
    let (c0, r0) = parse_cell(&first)?;
    let (c1, r1) = parse_cell(&last)?;
    Some((
        sheet,
        r0.min(r1),
        c0.min(c1),
        r0.max(r1),
        c0.max(c1),
    ))
}
fn parse_cell(text: &str) -> Option<(u32, u32)> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut letters = String::new();
    let mut digits = String::new();
    let mut saw_digit = false;
    for ch in trimmed.chars() {
        if ch == '$' {
            continue;
        }
        if ch.is_ascii_alphabetic() && !saw_digit {
            letters.push(ch.to_ascii_uppercase());
        } else if ch.is_ascii_digit() {
            saw_digit = true;
            digits.push(ch);
        } else {
            return None;
        }
    }
    if letters.is_empty() || digits.is_empty() {
        return None;
    }
    let mut column = 0u32;
    for ch in letters.chars() {
        column = column
            .checked_mul(26)?
            .checked_add(ch as u32 - 'A' as u32 + 1)?;
    }
    let row: u32 = digits.parse().ok()?;
    if column == 0 || row == 0 {
        return None;
    }
    Some((column - 1, row - 1))
}

#[cfg(test)]
#[path = "chart_data_tests.rs"]
mod tests;
