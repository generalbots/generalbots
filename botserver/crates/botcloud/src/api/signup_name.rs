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

/// Derives the org/bot name a signup will persist. Uses the requested name when
/// present, else the email local part, and never returns markup. The charset
/// implementation lives in `crate::bot_create::name` so additional-bot creation
/// (#4232) applies the exact same policy.
pub(super) fn derive(raw: Option<&str>, email: &str) -> Result<String, &'static str> {
    crate::bot_create::name::derive_from_request(raw, email)
}

/// `400` response body for a name that has no identifier characters left.
pub(super) fn invalid_name_response(message: &'static str) -> (StatusCode, String) {
    (
        StatusCode::BAD_REQUEST,
        serde_json::json!({ "error": "invalid_bot_name", "message": message }).to_string(),
    )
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
