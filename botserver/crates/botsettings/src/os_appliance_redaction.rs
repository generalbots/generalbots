//! OS diagnostic bundles share the same complete header and quoted-field
//! handling as other error and export surfaces (#3575).

pub(super) use botsecurity_core::redaction::redact_secrets as redact;

#[cfg(test)]
mod tests {
    use super::*;
    use botsecurity_core::redaction::REDACTED;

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
        assert_eq!(redact(text), text);
    }
}
