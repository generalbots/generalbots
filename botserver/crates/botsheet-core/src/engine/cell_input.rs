//! Editing commands operate on unsaved input. All public offsets are UTF-16.
use super::{
    lexer::{lex, TokenKind},
    references::Reference,
};

pub enum Command {
    Cycle,
    LineBreak,
}

#[derive(Debug, PartialEq)]
pub struct Edit {
    pub text: String,
    pub start: usize,
    pub end: usize,
    pub changed: bool,
}

pub fn normalize_newlines(input: &str) -> String {
    if !input.contains('\r') {
        return input.to_owned();
    }
    input.replace("\r\n", "\n").replace('\r', "\n")
}

fn byte_offset(input: &str, mut units: usize) -> Option<usize> {
    for (idx, ch) in input.char_indices() {
        if units == 0 {
            return Some(idx);
        }
        units = units.checked_sub(ch.len_utf16())?;
    }
    (units == 0).then_some(input.len())
}

/// Reject invalid selections, including offsets inside a surrogate pair.
pub fn edit_cell_input(text: &str, start: usize, end: usize, command: Command) -> Option<Edit> {
    if start > end {
        return None;
    }
    let left = byte_offset(text, start)?;
    let right = byte_offset(text, end)?;
    let mut result = Edit {
        text: text.into(),
        start,
        end,
        changed: false,
    };
    if matches!(command, Command::LineBreak) {
        result.text.replace_range(left..right, "\n");
        result.start = start + 1;
        result.end = result.start;
        result.changed = result.text != text;
        return Some(result);
    }
    let Some(tokens) = text.strip_prefix('=').and_then(|s| lex(s).ok()) else {
        return Some(result);
    };
    for token in tokens {
        let (TokenKind::Reference(raw) | TokenKind::SheetRef(raw)) = token.kind else {
            continue;
        };
        let last = token.end + 1;
        let old = raw.rsplit('!').next()?;
        let first = last - old.len();
        if left < first || right > last || text[last..].trim_start().starts_with('(') {
            continue;
        }
        let Some(reference) = Reference::parse(&raw) else {
            continue;
        };
        if reference.row >= 1_048_576 || reference.col >= 16_384 {
            continue;
        }
        let (col, row) = match (reference.col_absolute, reference.row_absolute) {
            (false, false) => (true, true),
            (true, true) => (false, true),
            (false, true) => (true, false),
            (true, false) => (false, false),
        };
        let mut new = old.replace('$', "");
        if row {
            new.insert(new.find(|c: char| c.is_ascii_digit())?, '$');
        }
        if col {
            new.insert(0, '$');
        }
        // Align selection to the same letters/digits when anchors move.
        let base = start - (left - first);
        let map = |pos| {
            let count = old[..pos - first].bytes().filter(|c| *c != b'$').count();
            base + new
                .bytes()
                .enumerate()
                .filter(|(_, c)| *c != b'$')
                .take(count)
                .last()
                .map_or(0, |(idx, _)| idx + 1)
        };
        result.start = map(left);
        result.end = map(right);
        result.text.replace_range(first..last, &new);
        result.changed = true;
        break;
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_presses() {
        let mut text = String::from("=SUM(B2:C5)+\"B2\"");
        let mut caret = 6;
        for (reference, offset) in [("$B$2", 7), ("B$2", 6), ("$B2", 7), ("B2", 6)] {
            let edit = edit_cell_input(&text, caret, caret, Command::Cycle).expect("valid caret");
            assert!(edit.changed);
            assert_eq!(edit.text, format!("=SUM({reference}:C5)+\"B2\""));
            assert_eq!((edit.start, edit.end), (offset, offset));
            caret = edit.end;
            text = edit.text;
        }
    }

    #[test]
    fn unicode_selection_and_literals() {
        let formula = "=\"😀\"&'Q1''s data'!b2";
        let n = formula.encode_utf16().count();
        let edit = edit_cell_input(formula, n - 2, n, Command::Cycle).expect("valid selection");
        assert_eq!(edit.text, "=\"😀\"&'Q1''s data'!$b$2");
        assert_eq!((edit.start, edit.end), (n - 2, n + 2));
        assert!(edit_cell_input(formula, 3, 3, Command::Cycle).is_none());
        for (text, pos) in [("=\"B2\"", 3), ("=LOG10(A2)", 3), ("B2", 1), ("=XFE2", 3)] {
            assert!(
                !edit_cell_input(text, pos, pos, Command::Cycle)
                    .expect("valid")
                    .changed
            );
        }
    }

    #[test]
    fn line_break() {
        let edit =
            edit_cell_input("first second", 5, 6, Command::LineBreak).expect("valid selection");
        assert_eq!(edit.text, normalize_newlines("first\r\nsecond"));
        assert_eq!((edit.start, edit.end), (6, 6));
    }
}
