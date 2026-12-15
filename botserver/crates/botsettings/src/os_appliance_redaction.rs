//! #3575 — `Authorization` header values need a pre-pass before the shared
//! redaction rule set runs.
//!
//! The shared patterns mask an `Authorization:` header as one whitespace-
//! delimited value, so they consume the scheme word (`Bearer`) and the bare
//! `bearer <token>` rule never sees the token behind it. A short platform
//! cookie (`gb_` plus seven characters) is below the shared `gb_` minimum and
//! survives such a pass. Masking the whole header value here keeps the
//! credential out of the bundle; the shared rules still mask every other shape
//! (assignments, connection strings, JWTs, provider keys).

use botsecurity_core::redaction::REDACTED;

const KEYWORD: &str = "authorization";

/// Redacts a diagnostics string: header values first, then the shared rules.
pub(super) fn redact(text: &str) -> String {
    let masked = mask_authorization_values(text);
    botsecurity_core::redaction::redact_secrets(&masked)
}

/// Replaces the value of every `Authorization:` header with the shared marker.
///
/// A plain header value runs to the end of its line (that is what an HTTP
/// header value is). A quoted value — a JSON log field — ends at its closing
/// quote, so the rest of the record stays readable.
fn mask_authorization_values(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    while let Some(found) = lower[cursor..].find(KEYWORD) {
        let start = cursor + found;
        let end = start + KEYWORD.len();
        let replacement = match (has_word_boundaries(&lower, start, end), value_start(&lower, end))
        {
            (true, Some(value_start)) => Some((value_start, value_end(text, value_start))),
            _ => None,
        };
        let Some((value_start, value_end)) = replacement else {
            out.push_str(&text[cursor..end]);
            cursor = end;
            continue;
        };
        out.push_str(&text[cursor..value_start]);
        out.push_str(REDACTED);
        cursor = value_end;
    }
    out.push_str(&text[cursor..]);
    out
}

fn has_word_boundaries(text: &str, start: usize, end: usize) -> bool {
    let before = text[..start].chars().next_back();
    let after = text[end..].chars().next();
    !before.is_some_and(is_word_char) && !after.is_some_and(is_word_char)
}

fn is_word_char(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_'
}

/// Position of the header value, accepting `key: value` and `"key": value`.
fn value_start(text: &str, from: usize) -> Option<usize> {
    let mut index = skip_blanks(text.as_bytes(), from);
    if text.as_bytes().get(index) == Some(&b'"') {
        index = skip_blanks(text.as_bytes(), index + 1);
    }
    if text.as_bytes().get(index) != Some(&b':') {
        return None;
    }
    Some(skip_blanks(text.as_bytes(), index + 1))
}

fn skip_blanks(bytes: &[u8], mut index: usize) -> usize {
    while matches!(bytes.get(index), Some(&b' ') | Some(&b'\t')) {
        index += 1;
    }
    index
}

fn value_end(text: &str, start: usize) -> usize {
    let bytes = text.as_bytes();
    let quote = match bytes.get(start) {
        Some(&quote) if quote == b'"' || quote == b'\'' => quote,
        _ => {
            return text[start..]
                .find('\n')
                .map_or(bytes.len(), |offset| start + offset);
        }
    };
    text[start + 1..]
        .find(quote as char)
        .map_or(bytes.len(), |offset| start + offset + 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_authorization_value_is_masked_with_its_scheme() {
        let masked = redact("Authorization: Bearer gb_abc_123");
        assert!(!masked.contains("gb_abc_123"), "token leaked: {masked}");
        assert!(masked.contains(REDACTED), "no marker in {masked}");
    }

    #[test]
    fn a_quoted_value_keeps_the_rest_of_the_record() {
        let masked = redact(r#"{"authorization":"Bearer abcdefgh","user":"ana"}"#);
        assert!(!masked.contains("abcdefgh"), "token leaked: {masked}");
        assert!(masked.contains(r#""user":"ana""#), "record lost: {masked}");
    }

    #[test]
    fn text_without_an_authorization_header_is_unchanged() {
        let text = "kernel=6.8\nnormal line stays";
        assert_eq!(mask_authorization_values(text), text);
    }
}
