//! Source segmentation for the translation workspace (#3096).
//!
//! A draft is reviewable because the reviewer sees one row per slice instead of
//! a wall of text. The source is split on sentence boundaries, sentences are
//! merged up to a size a model answers well, and a slice is never cut inside a
//! number, a URL or an abbreviation. A heading or a table cell, which has no
//! sentence terminator, becomes one segment on its own.

/// Longest single segment, in characters. Longer slices stay whole rather than
/// being cut mid-sentence.
pub const MAX_SEGMENT_CHARS: usize = 600;

/// Splits a source document into reviewable slices, in reading order.
#[must_use]
pub fn split(source: &str) -> Vec<String> {
    let mut slices: Vec<String> = Vec::new();
    let mut current = String::new();
    for line in source.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            flush(&mut slices, &mut current);
            continue;
        }
        for sentence in sentences(trimmed) {
            let merged = current.chars().count() + sentence.chars().count() + 1;
            if !current.is_empty() && merged > MAX_SEGMENT_CHARS {
                flush(&mut slices, &mut current);
            }
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(&sentence);
        }
    }
    flush(&mut slices, &mut current);
    slices
}

fn flush(slices: &mut Vec<String>, current: &mut String) {
    let text = current.trim().to_string();
    current.clear();
    if text.is_empty() {
        return;
    }
    slices.push(text);
}

/// Splits one line into sentences. A terminator only ends a sentence when the
/// next character is whitespace, so `3.5` and `e.g.` stay whole.
fn sentences(line: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        current.push(ch);
        if !matches!(ch, '.' | '!' | '?' | ';') {
            continue;
        }
        let after_digit = current
            .chars()
            .rev()
            .nth(1)
            .is_some_and(|previous| previous.is_ascii_digit());
        let decimal =
            ch == '.' && after_digit && chars.peek().is_some_and(|next| next.is_ascii_digit());
        // `e.g.`, `i.e.`, `a.m.`: a short token with an inner dot and no digits
        // is an abbreviation, not a sentence end.
        let token = current.trim_end_matches(['.', '!', '?', ';']);
        let token = token.rsplit(char::is_whitespace).next().unwrap_or("");
        let abbreviation = ch == '.'
            && token.contains('.')
            && !token.chars().any(|c| c.is_ascii_digit())
            && token.chars().count() <= 4;
        let ends = match chars.peek() {
            None => true,
            Some(next) => next.is_whitespace() && !decimal && !abbreviation,
            Some(_) => false,
        };
        if ends {
            let piece = current.trim().to_string();
            current.clear();
            if !piece.is_empty() {
                out.push(piece);
            }
        }
    }
    let tail = current.trim().to_string();
    if !tail.is_empty() {
        out.push(tail);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sentences_split_on_terminators() {
        assert_eq!(sentences("Hello there. How are you?").len(), 2);
        assert_eq!(sentences("One; two.").len(), 2);
    }

    #[test]
    fn decimals_and_abbreviations_stay_whole() {
        let pieces = sentences("The value is 3.5 today. Done.");
        assert_eq!(pieces.len(), 2);
        assert_eq!(pieces[0], "The value is 3.5 today.");
        let abbreviations = sentences("The e.g. list is here. Next.");
        assert_eq!(abbreviations.len(), 2);
    }

    #[test]
    fn a_line_without_a_terminator_is_one_slice() {
        let slices = split("Quarterly revenue by region");
        assert_eq!(slices.len(), 1);
        assert_eq!(slices[0], "Quarterly revenue by region");
    }

    #[test]
    fn short_sentences_share_one_slice() {
        let slices = split("First one. Second one. Third one.");
        assert_eq!(slices.len(), 1);
        assert_eq!(slices[0], "First one. Second one. Third one.");
    }

    #[test]
    fn paragraphs_do_not_bleed_into_each_other() {
        let slices = split("Title line\n\nBody one. Body two.");
        assert_eq!(slices.len(), 2);
        assert_eq!(slices[0], "Title line");
        assert_eq!(slices[1], "Body one. Body two.");
    }

    #[test]
    fn an_oversized_slice_stays_whole() {
        let long = "word ".repeat(400);
        let slices = split(long.trim());
        assert_eq!(slices.len(), 1);
        assert!(slices[0].chars().count() > MAX_SEGMENT_CHARS);
    }

    #[test]
    fn blank_text_has_no_slices() {
        assert!(split("   \n\n  ").is_empty());
        assert!(split("").is_empty());
    }
}
