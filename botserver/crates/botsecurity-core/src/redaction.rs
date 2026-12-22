//! #3575 — one redaction rule set for diagnostics, exports and errors.
//!
//! Three surfaces previously carried their own hand-written patterns: the OS
//! diagnostics bundle, the event/export redactor and the error sanitizer. A
//! credential shape added to one was silently missing from the other two, so a
//! support bundle could leak a token the error path already masked.
//!
//! [`redact_secrets`] is the shared pattern layer. It masks credentials without
//! needing a caller-supplied list of known values; callers that also know the
//! literal secret values replace those first and then run this pass.

use std::sync::OnceLock;

/// Mask used by the generic diagnostics/export pass.
pub const REDACTED: &str = "[REDACTED]";

/// Masks every credential shape in `text`, all occurrences included.
///
/// The pass is pattern-based and deliberately conservative: over-redacting a
/// support report is preferable to leaking a token. It never panics and always
/// returns a string.
#[must_use]
pub fn redact_secrets(text: &str) -> String {
    redact_secrets_with_marker(text, REDACTED)
}

/// Same rules with a caller-specific marker, so an existing surface keeps its
/// stable marker (`[CREDENTIAL_REDACTED]` in error responses) while sharing the
/// patterns with diagnostics and exports.
#[must_use]
pub fn redact_secrets_with_marker(text: &str, marker: &str) -> String {
    let mut result = mask_quoted_fields(text, marker);
    for pattern in patterns() {
        if let std::borrow::Cow::Owned(masked) =
            pattern.replace_all(&result, regex::NoExpand(marker))
        {
            result = masked;
        }
    }
    result
}

/// Whether the text contains any credential shape this pass would mask.
#[must_use]
pub fn contains_secret(text: &str) -> bool {
    quoted_fields().is_some_and(|re| re.is_match(text))
        || patterns().iter().any(|pattern| pattern.is_match(text))
}

/// Preserve adjacent JSON fields and consume escaped quotes as part of the
/// credential. Also accept single quotes and diagnostics cut off mid-value.
fn quoted_fields() -> Option<&'static regex::Regex> {
    static CACHE: OnceLock<Option<regex::Regex>> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            regex::Regex::new(concat!(
                r#"(?is)(?P<key>["']?\b(?:password|passwd|pwd|secret|token|api[_-]?key|"#,
                r#"(?:gb[_-])?(?:access|refresh|id|csrf|xsrf|auth|vault)[_-]?token|client[_-]?secret|"#,
                r#"session[_-]?id|gb[_-]session|private[_-]?key|(?:proxy-)?authorization|"#,
                r#"(?:set-)?cookie|x-(?:api-key|(?:auth|csrf|xsrf|vault)-token))["']?\s*[:=]\s*)"#,
                r#"(?:(?P<double>")(?:[^"\\]|\\.)*"?|'(?:[^'\\]|\\.)*'?)"#,
            ))
            .map_err(|error| log::error!("Quoted credential pattern failed to compile: {error}"))
            .ok()
        })
        .as_ref()
}

fn mask_quoted_fields(text: &str, marker: &str) -> String {
    let Some(re) = quoted_fields() else {
        return text.to_owned();
    };
    re.replace_all(text, |fields: &regex::Captures<'_>| {
        let quote = if fields.name("double").is_some() {
            '"'
        } else {
            '\''
        };
        let key = fields.name("key").map_or("", |m| m.as_str());
        format!("{key}{quote}{marker}{quote}")
    })
    .into_owned()
}

/// The shared patterns. Compiled once per process; a failed compile is logged
/// and skipped so a redaction path never aborts.
fn patterns() -> &'static [regex::Regex] {
    static CACHE: OnceLock<Vec<regex::Regex>> = OnceLock::new();
    CACHE.get_or_init(|| {
        const PATTERNS: [&str; 14] = [
            // Process multiline keys before any rule can consume the opening
            // delimiter. A truncated diagnostic ends inside the key.
            r"-----BEGIN [A-Z0-9 -]*PRIVATE KEY-----(?s:.*?)(?:-----END [A-Z0-9 -]*PRIVATE KEY-----|\z)",
            // Consume the entire field before masking individual assignments.
            // Some schemes have spaces and comma-separated parameters.
            r"(?i)\b(?:(?:proxy-)?authorization|(?:set-)?cookie|x-(?:api-key|(?:auth|csrf|xsrf|vault)-token))[ \t]*:[^\r\n]+",
            // Key=value / Key: value credential assignments.
            r"(?i)\b(password|passwd|pwd|secret|token|api[_-]?key|(?:gb[_-])?(?:access|refresh|id|csrf|xsrf|auth|vault)[_-]?token|client[_-]?secret|session[_-]?id|gb[_-]session|private[_-]?key)\s*[=:]\s*[^\s,;]+",
            // Bare bearer/basic schemes.
            r"(?i)\bbearer\s+[A-Za-z0-9\-._~+/]+=*",
            r"(?i)\bbasic\s+[A-Za-z0-9+/]{8,}=*",
            // JWTs (header.payload.signature).
            r"\beyJ[A-Za-z0-9_\-]+\.[A-Za-z0-9_\-]+\.[A-Za-z0-9_\-]+",
            // Cloud/provider keys.
            r"AKIA[0-9A-Z]{16}",
            r"sk-[A-Za-z0-9_-]{20,}",
            r"gh[pousr]_[A-Za-z0-9]{20,}",
            r"xox[baprs]-[A-Za-z0-9-]{10,}",
            // Connection strings with inline credentials.
            r"(?i)\b(postgres|postgresql|mysql|mariadb|mongodb\+srv|mongodb|redis|rediss|valkey|amqps?|kafka(\+ssl)?|ldaps?|ftps?|sftp|smb|https?)://[^\s/:@]+:[^\s@]+@[^\s]+",
            r"(?i)\bjdbc:[^\s]+",
            // `gb_`-prefixed platform tokens (session cookies) and query tokens.
            r"\bgb_[A-Za-z0-9_\-]{8,}",
            r"(?i)[?&](token|access_token|link)=[^&#\s]+",
        ];
        PATTERNS
            .iter()
            .filter_map(|pattern| match regex::Regex::new(pattern) {
                Ok(regex) => Some(regex),
                Err(e) => {
                    log::error!("redaction pattern failed to compile ({pattern}): {e}");
                    None
                }
            })
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_masked(input: &str, secret: &str) {
        let output = redact_secrets(input);
        assert!(
            !output.contains(secret),
            "secret <{secret}> leaked from <{input}> as <{output}>"
        );
        assert!(output.contains(REDACTED), "no marker in <{output}>");
    }

    #[test]
    fn diagnostics_lines_mask_every_occurrence() {
        let line = "token=first-secret\nlater token=second-secret\nnormal line stays";
        let output = redact_secrets(line);
        assert!(!output.contains("first-secret"));
        assert!(!output.contains("second-secret"));
        assert!(output.contains("normal line stays"));
    }

    #[test]
    fn export_rows_mask_credentials_but_keep_columns() {
        let csv = "id,name,note\n1,ana,token=abc123secret\n2,bob,token=def456secret";
        let output = redact_secrets(csv);
        assert!(!output.contains("abc123secret"));
        assert!(!output.contains("def456secret"));
        assert!(output.contains("id,name,note"));
        assert!(output.contains("1,ana,"));
    }

    #[test]
    fn error_strings_mask_authorization_and_connection_strings() {
        assert_masked(
            "provider 401: Authorization: Bearer topsecretvalue",
            "topsecretvalue",
        );
        assert_masked("postgres://admin:hunter2@db:5432/app", "hunter2");
        assert_masked(
            "jwt eyJhbGciOiJIUzI1NiJ9.cGF5bG9hZA.c2ln",
            "eyJhbGciOiJIUzI1NiJ9",
        );
    }

    #[test]
    fn test_complete_authorization_fields_are_masked_independently() {
        let headers = "Authorization: Bearer sample-value\r\nX-Status: ok\r\n\
                       proxy-Authorization: Basic dGVzdA==\n\
                       Authorization: Digest username=\"sample\", response=\"other\"";
        assert_eq!(
            redact_secrets(headers),
            "[REDACTED]\r\nX-Status: ok\r\n[REDACTED]\n[REDACTED]"
        );
        assert_eq!(redact_secrets_with_marker("token=example", "$0"), "$0");
    }

    #[test]
    fn headers_are_masked_as_whole_fields_including_short_cookies() {
        for header in [
            "Cookie",
            "set-cookie",
            "X-Api-Key",
            "X-CSRF-Token",
            "X-Vault-Token",
        ] {
            let line = format!("{header}: sid=short; other=second\r\nstatus: ok");
            assert!(contains_secret(&line));
            assert_eq!(redact_secrets(&line), "[REDACTED]\r\nstatus: ok");
        }
    }

    #[test]
    fn private_key_masking_precedes_assignments_and_handles_truncation() {
        let partial = "secret=-----BEGIN OPENSSH PRIVATE KEY-----\nfixture-body\n";
        assert_masked(partial, "fixture-body");
        let whole = format!("{partial}-----END OPENSSH PRIVATE KEY-----\nstatus: ok");
        assert_eq!(redact_secrets(&whole), "[REDACTED]\nstatus: ok");
        let double = format!("{whole}\n{whole}");
        assert_eq!(redact_secrets(&double).matches("status: ok").count(), 2);
        assert!(!redact_secrets(&double).contains("fixture-body"));
    }

    #[test]
    fn platform_tokens_and_query_parameters_are_masked() {
        assert_masked("cookie gb-access-token=gb_abcdef123456", "gb_abcdef123456");
        assert_masked("/callback?token=leaked-value&x=1", "leaked-value");
    }

    #[test]
    fn quoted_credentials_preserve_json_siblings_and_literal_markers(
    ) -> Result<(), serde_json::Error> {
        let record = r#"{"authorization":"Digest username=\"someone\", response=\"value\"","password":"two words, more","session_id":"abc","user":"ana"}"#;
        assert!(contains_secret(record));
        let masked = redact_secrets_with_marker(record, "$0");
        let parsed: serde_json::Value = serde_json::from_str(&masked)?;
        assert_eq!(parsed["authorization"], "$0");
        assert_eq!(parsed["password"], "$0");
        assert_eq!(parsed["session_id"], "$0");
        assert_eq!(parsed["user"], "ana");
        Ok(())
    }

    #[test]
    fn quoted_assignments_include_spaces_escapes_and_partial_values() {
        for input in [
            r#"password='with \' and remainder'"#,
            r#"{"Set-Cookie":"sid=short; other=remainder"}"#,
            r#""client_secret": "cut off remainder"#,
            r#""refreshToken": "leading \"quote\" remainder""#,
            r#"gb_session=remainder"#,
            r#""gb_access_token":"remainder""#,
        ] {
            assert!(contains_secret(input));
            assert_masked(input, "remainder");
        }
    }

    #[test]
    fn ordinary_prose_is_not_redacted() {
        let prose = "the quick brown fox jumps over the lazy dog";
        assert_eq!(redact_secrets(prose), prose);
        assert!(!contains_secret(prose));
    }

    #[test]
    fn a_custom_marker_keeps_the_surface_stable() {
        let output = redact_secrets_with_marker("password=hunter2", "[CREDENTIAL_REDACTED]");
        assert_eq!(output, "[CREDENTIAL_REDACTED]");
    }

    #[test]
    fn detection_agrees_with_redaction() {
        assert!(contains_secret("api_key=abc"));
        assert!(!contains_secret("nothing to see"));
    }
}
