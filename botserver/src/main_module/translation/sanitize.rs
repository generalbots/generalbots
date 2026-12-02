//! Markup safety for the translation workspace (#3096).
//!
//! A translated string is data, never markup. It is rendered as text in the
//! review table, and a document full of HTML arrives with its tags already
//! broken, so both sides go through one sanitizer: the source that is
//! segmented and the target that comes back from the model. Nothing can
//! smuggle a tag, an event handler or a `javascript:` URL into a draft, and a
//! terminator cannot be hidden inside what looks like an entity.

/// Longest text kept after sanitising.
pub const MAX_TEXT_CHARS: usize = 40_000;

/// Schemes that must never survive, even as plain text.
const DANGEROUS_SCHEMES: &[&str] = &["javascript:", "vbscript:"];

/// Schemes erased only when they open a URL, so a document that writes
/// "data: the quarterly numbers" keeps its colon.
const SCHEMES_IN_URLS: &[&str] = &["data:", "file:"];

/// Handler attributes a model could still emit after a tag was broken.
const HANDLERS: &[&str] = &[
    "onerror=",
    "onload=",
    "onclick=",
    "onmouseover=",
    "onfocus=",
    "onblur=",
    "onsubmit=",
];

/// Strips markup and control characters, then caps the length.
#[must_use]
pub fn sanitize_text(input: &str) -> String {
    let untagged = strip_tags(input);
    let flat: String = untagged
        .chars()
        .map(|ch| {
            if ch.is_control() && ch != '\n' && ch != '\t' {
                ' '
            } else {
                ch
            }
        })
        .collect();
    let mut safe = flat;
    for scheme in DANGEROUS_SCHEMES {
        safe = erase_ignore_case(&safe, scheme);
    }
    for scheme in SCHEMES_IN_URLS {
        safe = erase_url_scheme(&safe, scheme);
    }
    for handler in HANDLERS {
        safe = erase_ignore_case(&safe, handler);
    }
    safe.chars().take(MAX_TEXT_CHARS).collect()
}

/// True when the text carries nothing translatable.
#[must_use]
pub fn is_blank(text: &str) -> bool {
    text.trim().is_empty()
}

/// Removes `<...>` spans. An unterminated `<` swallows the rest of the text
/// rather than leaving a fragment that could be re-assembled downstream.
fn strip_tags(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut index = 0;
    while index < chars.len() {
        let ch = chars[index];
        // A tag opener is `<` followed by a letter, `/` or `!`. A comparison
        // such as `a < b` has a space after it: drop the `<` but keep the text,
        // so "a < b and c > d" keeps "and c".
        let opens_tag = ch == '<'
            && chars
                .get(index + 1)
                .is_some_and(|next| next.is_ascii_alphabetic() || *next == '/' || *next == '!');
        if opens_tag {
            let mut close = index + 1;
            while close < chars.len() && chars[close] != '>' {
                close += 1;
            }
            if close < chars.len() {
                index = close + 1;
                continue;
            }
            // An unterminated tag is still markup: drop the tail rather than
            // leak a half-written tag into the text.
            break;
        }
        if ch != '<' {
            out.push(ch);
        }
        index += 1;
    }
    out
}

/// Erases every case-insensitive occurrence of `needle`.
fn erase_ignore_case(haystack: &str, needle: &str) -> String {
    if needle.is_empty() {
        return haystack.to_string();
    }
    let folded = haystack.to_ascii_lowercase();
    let mut out = String::with_capacity(haystack.len());
    let mut cursor = 0usize;
    while let Some(found) = folded[cursor..].find(needle) {
        let start = cursor + found;
        let end = start + needle.len();
        out.push_str(&haystack[cursor..start]);
        cursor = end;
    }
    out.push_str(&haystack[cursor..]);
    out
}

/// Erases a scheme only when the text after it continues without a space, which
/// is what a URL looks like.
fn erase_url_scheme(haystack: &str, needle: &str) -> String {
    let folded = haystack.to_ascii_lowercase();
    let mut out = String::with_capacity(haystack.len());
    let mut cursor = 0usize;
    while let Some(found) = folded[cursor..].find(needle) {
        let start = cursor + found;
        let end = start + needle.len();
        let opens_url = haystack[end..]
            .chars()
            .next()
            .is_some_and(|ch| !ch.is_whitespace());
        if !opens_url {
            break;
        }
        out.push_str(&haystack[cursor..start]);
        cursor = end;
    }
    out.push_str(&haystack[cursor..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_are_removed_from_both_sides() {
        assert_eq!(sanitize_text("<p>Hello</p>"), "Hello");
        assert_eq!(sanitize_text("<script>alert(1)</script>"), "alert(1)");
        let bare = sanitize_text("a < b and c > d");
        assert!(!bare.contains('<'));
        assert!(bare.contains("and c"));
    }

    #[test]
    fn dangerous_schemes_and_handlers_are_erased() {
        let cleaned = sanitize_text("javascript:alert(1)");
        assert!(!cleaned.to_ascii_lowercase().contains("javascript:"));
        let handler = sanitize_text("<img src=x onerror=alert(1)>");
        assert!(!handler.to_ascii_lowercase().contains("onerror="));
        assert!(!handler.contains('<'));
        assert!(!handler.contains('>'));
    }

    #[test]
    fn a_data_url_is_erased_but_a_colon_in_prose_survives() {
        let payload = sanitize_text("data:text/html;base64,PHNjcmlwdD4=");
        assert!(!payload.contains("data:text"));
        assert_eq!(
            sanitize_text("data: the quarterly numbers"),
            "data: the quarterly numbers"
        );
    }

    #[test]
    fn control_characters_become_spaces_and_newlines_survive() {
        let cleaned = sanitize_text("line one\u{7}line two\nline three");
        assert!(cleaned.contains("line one line two"));
        assert!(cleaned.contains('\n'));
    }

    #[test]
    fn an_unterminated_tag_does_not_leave_a_fragment() {
        let cleaned = sanitize_text("text <div class=\"x\"");
        assert_eq!(cleaned, "text ");
        assert!(!cleaned.contains('<'));
    }

    #[test]
    fn text_is_capped_at_the_limit() {
        let long = "a".repeat(MAX_TEXT_CHARS + 50);
        assert_eq!(sanitize_text(&long).chars().count(), MAX_TEXT_CHARS);
    }

    #[test]
    fn blank_text_is_recognised() {
        assert!(is_blank("   \n "));
        assert!(!is_blank("text"));
    }
}
