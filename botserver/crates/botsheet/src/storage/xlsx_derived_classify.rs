//! Classification of derived formula references (#4691).
//!
//! The cell-reference extractor follows A1 and sheet-qualified references.
//! Formulas can also read data through defined names, structured table
//! references (`Table[Column]`, `[@Column]`) and dynamic spill/array
//! constructs (`A1#`, `FILTER`, `SEQUENCE`, …). This scanner classifies those
//! references without evaluating the workbook or touching the network; the
//! dependency guard resolves or refuses them.

const DYNAMIC_FUNCTIONS: &[&str] = &[
    "FILTER",
    "SORT",
    "SORTBY",
    "UNIQUE",
    "SEQUENCE",
    "RANDARRAY",
    "TOCOL",
    "TOROW",
    "WRAPCOLS",
    "WRAPROWS",
    "HSTACK",
    "VSTACK",
    "CHOOSEROWS",
    "CHOOSECOLS",
    "TAKE",
    "DROP",
    "EXPAND",
    "GROUPBY",
    "PIVOTBY",
    "TEXTSPLIT",
    "ANCHORARRAY",
    "MAP",
    "REDUCE",
    "SCAN",
    "BYROW",
    "BYCOL",
    "MAKEARRAY",
    "LAMBDA",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NameRef {
    /// Sheet qualifier before `!`, when the formula names one.
    pub(crate) sheet: Option<String>,
    pub(crate) name: String,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct FormulaDerivedRefs {
    pub(crate) names: Vec<NameRef>,
    /// `Some(table)` for `Table[Column]`, `None` for a bare `[Column]` ref.
    pub(crate) tables: Vec<Option<String>>,
    pub(crate) spill_operator: bool,
    pub(crate) dynamic_function: Option<String>,
}

impl FormulaDerivedRefs {
    pub(crate) fn is_dynamic(&self) -> bool {
        self.spill_operator || self.dynamic_function.is_some()
    }

    fn push_name(&mut self, sheet: Option<String>, name: &str) {
        if name.is_empty() {
            return;
        }
        let duplicate = self.names.iter().any(|existing| {
            existing.name.eq_ignore_ascii_case(name)
                && match (&existing.sheet, &sheet) {
                    (None, None) => true,
                    (Some(left), Some(right)) => left.eq_ignore_ascii_case(right),
                    _ => false,
                }
        });
        if !duplicate {
            self.names.push(NameRef {
                sheet,
                name: name.to_string(),
            });
        }
    }

    fn push_table(&mut self, name: Option<String>) {
        let duplicate = self.tables.iter().any(|existing| match (existing, &name) {
            (None, None) => true,
            (Some(left), Some(right)) => left.eq_ignore_ascii_case(right),
            _ => false,
        });
        if !duplicate {
            self.tables.push(name);
        }
    }
}

/// Classifies the derived references in a formula body (with or without `=`).
pub(crate) fn classify_formula(formula: &str) -> FormulaDerivedRefs {
    let mut out = FormulaDerivedRefs::default();
    let mut i = 0usize;
    let mut pending_sheet: Option<String> = None;
    while i < formula.len() {
        let ch = match formula[i..].chars().next() {
            Some(ch) => ch,
            None => break,
        };
        if ch.is_whitespace() {
            i += ch.len_utf8();
            continue;
        }
        if ch == '"' {
            i = skip_double_quoted(formula, i);
            continue;
        }
        if ch == '\'' {
            let (next, content) = scan_single_quoted(formula, i);
            i = next;
            if formula[i..].trim_start().starts_with('!') {
                pending_sheet = Some(content);
            }
            continue;
        }
        if ch == '[' {
            if let Some((next, close, content)) = scan_bracket(formula, i) {
                if !is_external_bracket(formula, close) && looks_structured(content) {
                    out.push_table(None);
                }
                i = next;
                continue;
            }
            i += ch.len_utf8();
            continue;
        }
        if ch == '#' {
            // Error literal (#N/A, #REF!, #SPILL!) or the spill operator after
            // a reference. Spill suffixes are handled in the word branch.
            if matches!(formula[..i].chars().last(), Some(')') | Some(']')) {
                out.spill_operator = true;
                i += ch.len_utf8();
                continue;
            }
            i += ch.len_utf8();
            while i < formula.len() {
                let current = formula[i..].chars().next().unwrap_or('\0');
                if current.is_alphanumeric()
                    || matches!(current, '/' | '?' | '!' | '_' | '%')
                {
                    i += current.len_utf8();
                } else {
                    break;
                }
            }
            continue;
        }
        if ch.is_ascii_digit()
            || (ch == '.'
                && formula[i + 1..]
                    .chars()
                    .next()
                    .is_some_and(|next| next.is_ascii_digit()))
        {
            i = skip_number(formula, i);
            continue;
        }
        if ch.is_alphabetic() || matches!(ch, '_' | '\\' | '$') {
            let start = i;
            let mut end = start;
            for (offset, current) in formula[start..].char_indices() {
                if current.is_alphanumeric()
                    || matches!(current, '_' | '.' | '\\' | '?' | '$')
                {
                    end = start + offset + current.len_utf8();
                } else {
                    break;
                }
            }
            let token = &formula[start..end];
            i = end;
            let qualified_sheet = pending_sheet.take();
            if formula[i..].starts_with('#')
                && !formula[i + 1..]
                    .chars()
                    .next()
                    .is_some_and(|next| next.is_alphanumeric())
            {
                out.spill_operator = true;
                i += 1;
                continue;
            }
            if formula[i..].starts_with('!') {
                pending_sheet = Some(token.to_string());
                i += 1;
                continue;
            }
            if formula[i..].starts_with('[') {
                out.push_table(Some(token.to_string()));
                if let Some((next, _, _)) = scan_bracket(formula, i) {
                    i = next;
                    if formula[i..].starts_with('#') {
                        out.spill_operator = true;
                        i += 1;
                    }
                } else {
                    i += 1;
                }
                continue;
            }
            let after_token = formula[i..].trim_start();
            if after_token.starts_with('(') {
                let base = token.rsplit('.').next().unwrap_or(token);
                let upper = base.to_ascii_uppercase();
                if DYNAMIC_FUNCTIONS.contains(&upper.as_str()) && out.dynamic_function.is_none()
                {
                    out.dynamic_function = Some(upper);
                }
                continue;
            }
            if let Some(next) = skip_column_range(formula, i, token) {
                i = next;
                continue;
            }
            let upper = token.to_ascii_uppercase();
            if upper == "TRUE" || upper == "FALSE" {
                continue;
            }
            if token.starts_with('$')
                || botsheet_core::formulas::parse_cell_ref(token).is_some()
            {
                continue;
            }
            out.push_name(qualified_sheet, token);
            continue;
        }
        i += ch.len_utf8();
    }
    out
}

/// Consumes a numeric literal including decimals and exponents so the
/// exponent marker is not mistaken for a defined name.
fn skip_number(formula: &str, start: usize) -> usize {
    let bytes = formula.as_bytes();
    let mut i = start;
    while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
        i += 1;
    }
    if i < bytes.len() && matches!(bytes[i], b'e' | b'E') {
        let mut probe = i + 1;
        if probe < bytes.len() && matches!(bytes[probe], b'+' | b'-') {
            probe += 1;
        }
        let digits = probe;
        while probe < bytes.len() && bytes[probe].is_ascii_digit() {
            probe += 1;
        }
        if probe > digits {
            i = probe;
        }
    }
    i
}

/// Consumes a whole-column range such as `A:C` (with optional `$`) so the
/// column letters are not misclassified as defined names.
fn skip_column_range(formula: &str, after_token: usize, first: &str) -> Option<usize> {
    if !is_column_token(first) || !formula[after_token..].starts_with(':') {
        return None;
    }
    let rest = &formula[after_token + 1..];
    let mut consumed = 0usize;
    for ch in rest.chars() {
        if ch == '$' || ch.is_ascii_alphabetic() {
            consumed += ch.len_utf8();
        } else {
            break;
        }
    }
    if consumed == 0 || !is_column_token(&rest[..consumed]) {
        return None;
    }
    Some(after_token + 1 + consumed)
}

fn is_column_token(token: &str) -> bool {
    let letters = token.strip_prefix('$').unwrap_or(token);
    !letters.is_empty()
        && letters.len() <= 3
        && letters.chars().all(|ch| ch.is_ascii_alphabetic())
}

fn skip_double_quoted(formula: &str, start: usize) -> usize {
    let mut i = start + 1;
    while i < formula.len() {
        if formula[i..].starts_with('"') {
            if formula[i + 1..].starts_with('"') {
                i += 2;
                continue;
            }
            return i + 1;
        }
        let ch = formula[i..].chars().next().unwrap_or('\0');
        i += ch.len_utf8();
    }
    i
}

fn scan_single_quoted(formula: &str, start: usize) -> (usize, String) {
    let mut i = start + 1;
    let mut content = String::new();
    while i < formula.len() {
        if formula[i..].starts_with('\'') {
            if formula[i + 1..].starts_with('\'') {
                content.push('\'');
                i += 2;
                continue;
            }
            return (i + 1, content);
        }
        let ch = formula[i..].chars().next().unwrap_or('\0');
        content.push(ch);
        i += ch.len_utf8();
    }
    (i, content)
}

/// Returns `(next_index, close_bracket_index, inner_text)`.
fn scan_bracket(formula: &str, start: usize) -> Option<(usize, usize, &str)> {
    let mut depth = 0usize;
    let mut close = None;
    let mut i = start;
    while i < formula.len() {
        let ch = formula[i..].chars().next()?;
        if ch == '[' {
            depth += 1;
        } else if ch == ']' {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                close = Some(i);
                i += 1;
                break;
            }
        }
        i += ch.len_utf8();
    }
    let close = close?;
    Some((i, close, &formula[start + 1..close]))
}

fn looks_structured(content: &str) -> bool {
    let trimmed = content.trim();
    let Some(first) = trimmed.chars().next() else {
        return false;
    };
    if matches!(first, '@' | '#' | '[') {
        return true;
    }
    if first.is_alphabetic() || matches!(first, '_' | '\\') {
        // A bracketed comma list (`[a,b]`) is a preview array literal, not a
        // structured table reference.
        return !trimmed.contains(',');
    }
    false
}

fn is_external_bracket(formula: &str, close: usize) -> bool {
    let rest = &formula[close + 1..];
    let mut saw = false;
    for ch in rest.chars() {
        if ch.is_whitespace() && !saw {
            continue;
        }
        if ch == '!' {
            return saw;
        }
        if ch.is_alphanumeric() || matches!(ch, '_' | '.' | '\\' | '\'' | '$') {
            saw = true;
            continue;
        }
        return false;
    }
    false
}
