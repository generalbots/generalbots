//! Signup name constraint (#GHSA-2vw4-gh5r-3crr).
//!
//! `POST /api/cloud/auth/signup` is anonymous and its `bot_name` becomes the
//! organization name, which the super-admin cloud dashboard renders. The value
//! is therefore constrained here, before it feeds the organization, branch,
//! bot, bucket, workspace and domain names, to one documented identifier
//! charset: ASCII letters, digits, `-`, `_`, `.` and single spaces. Spaces are
//! normalized to `-` so the derived domain/bucket label stays valid; every
//! other character (markup, quotes, backslashes, control characters, accents)
//! is dropped. A name that ends up empty is refused by the caller.

use super::*;

/// Maps one input character onto the documented identifier charset. Single
/// spaces are accepted as a word separator and normalized to `-`; anything
/// else yields `None` and is dropped.
fn allowed_char(c: char) -> Option<char> {
    match c {
        'a'..='z' | '0'..='9' | '-' | '_' | '.' => Some(c),
        ' ' => Some('-'),
        _ => None,
    }
}

/// Derives the org/bot name a signup will persist. Uses the requested name when
/// present, else the email local part, and never returns markup.
pub(super) fn derive(raw: Option<&str>, email: &str) -> Result<String, &'static str> {
    let candidate = raw
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map_or_else(|| email_local(email), str::to_lowercase);
    let mut name = String::with_capacity(candidate.len());
    for ch in candidate.chars().filter_map(allowed_char) {
        if ch == '-' && (name.is_empty() || name.ends_with('-')) {
            continue;
        }
        name.push(ch);
    }
    let name = name.trim_end_matches('-').to_string();
    if name.is_empty() {
        return Err("The bot name must contain at least one letter or digit.");
    }
    Ok(name)
}

/// `400` response body for a name that has no identifier characters left.
pub(super) fn invalid_name_response(message: &'static str) -> (StatusCode, String) {
    (
        StatusCode::BAD_REQUEST,
        serde_json::json!({ "error": "invalid_bot_name", "message": message }).to_string(),
    )
}

fn email_local(email: &str) -> String {
    email.split('@').next().unwrap_or("default").to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::derive;

    #[test]
    fn plain_names_survive_normalized() {
        assert_eq!(derive(Some("MyAssistant"), "a@b.c").unwrap(), "myassistant");
        assert_eq!(
            derive(Some("  My Assistant  "), "a@b.c").unwrap(),
            "my-assistant"
        );
        assert_eq!(derive(Some("acme_inc.v2"), "a@b.c").unwrap(), "acme_inc.v2");
        assert_eq!(derive(Some("a  b"), "a@b.c").unwrap(), "a-b");
    }

    #[test]
    fn markup_and_punctuation_are_dropped() {
        // The GHSA payload: it must never reach the dashboard as markup.
        assert_eq!(
            derive(Some("<svg/onload=alert(1)>"), "a@b.c").unwrap(),
            "svgonloadalert1"
        );
        assert_eq!(
            derive(Some("o'brien & sons"), "a@b.c").unwrap(),
            "obrien-sons"
        );
        assert_eq!(derive(Some("caf\u{e9}"), "a@b.c").unwrap(), "caf");
    }

    #[test]
    fn empty_input_falls_back_to_the_email_local_part() {
        assert_eq!(derive(None, "Jane.Doe@example.com").unwrap(), "jane.doe");
        assert_eq!(derive(Some("   "), "acme@example.com").unwrap(), "acme");
    }

    #[test]
    fn a_name_without_identifier_characters_is_refused() {
        assert!(derive(Some("<>\"'\\"), "a@b.c").is_err());
        assert!(derive(None, "<>@example.com").is_err());
    }
}
