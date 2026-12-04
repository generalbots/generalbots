//! Short, user-facing reason for a failed mailbox sync (#3230).
//!
//! `user_email_accounts.last_error` keeps the full transport text. For a
//! refused credential that is the debug string of the IMAP client, e.g.
//! `IMAP login failed: No(No { information: "[AUTHENTICATIONFAILED] …", code:
//! None })`. The row and the log keep it; no client ever renders it. The UI
//! receives a stable [`MailFailureReason::code`] plus one plain sentence —
//! [`MailFailureReason::message_id`] is the catalogue key and
//! [`MailFailureReason::english`] the fallback for a catalogue that is not
//! loaded.

use botlib::i18n::{translate, Locale};

/// Why the last sync pass failed, reduced to what a person needs to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MailFailureReason {
    /// The server answered and refused the credential (IMAP or SMTP auth).
    Auth,
    /// The server was not reachable: DNS, TLS, TCP, timeout.
    Connect,
    /// Anything else: an unexpected reply, a missing folder, a database error.
    Unknown,
}

impl MailFailureReason {
    /// Stable machine token, used in JSON and in `data-` attributes.
    pub fn code(self) -> &'static str {
        match self {
            MailFailureReason::Auth => "auth_failed",
            MailFailureReason::Connect => "connect_failed",
            MailFailureReason::Unknown => "unknown",
        }
    }

    /// Catalogue key of the sentence shown to the user.
    pub fn message_id(self) -> &'static str {
        match self {
            MailFailureReason::Auth => "mail-sync-reason-auth",
            MailFailureReason::Connect => "mail-sync-reason-connect",
            MailFailureReason::Unknown => "mail-sync-reason-unknown",
        }
    }

    /// English sentence: the `data-i18n` fallback and the last resort when the
    /// catalogue cannot resolve the key.
    pub fn english(self) -> &'static str {
        match self {
            MailFailureReason::Auth => "The mail server rejected the username or password.",
            MailFailureReason::Connect => "The mail server could not be reached.",
            MailFailureReason::Unknown => {
                "The mailbox could not be synced. Check the account settings."
            }
        }
    }
}

/// What the mail libraries print when they refuse a credential.
const AUTH_MARKERS: [&str; 8] = [
    "authenticationfailed",
    "authentication failed",
    "login failed",
    "xoauth2",
    "invalid credentials",
    "credential",
    "refresh token",
    "authentication",
];

/// What the transport prints when the host could not be reached.
const CONNECT_MARKERS: [&str; 12] = [
    "connect failed",
    "connection refused",
    "connection timed out",
    "timed out",
    "timeout",
    "dns",
    "resolve",
    "tls",
    "ssl",
    "handshake",
    "network is unreachable",
    "connection reset",
];

/// Classifies the stored `last_error` text. Pure: the same input always yields
/// the same reason, duplicates of the match live here only.
pub fn classify(detail: &str) -> MailFailureReason {
    let lower = detail.to_ascii_lowercase();
    if AUTH_MARKERS.iter().any(|needle| lower.contains(needle)) {
        return MailFailureReason::Auth;
    }
    if CONNECT_MARKERS.iter().any(|needle| lower.contains(needle)) {
        return MailFailureReason::Connect;
    }
    MailFailureReason::Unknown
}

/// `(reason_code, reason)` for an account row.
///
/// Both are `None` for a healthy mailbox and for an empty `last_error`. The
/// `reason` is translated for `locale`; the caller keeps `last_error` itself
/// untouched for the log.
pub fn response_fields(
    last_error: Option<&str>,
    locale: &Locale,
) -> (Option<String>, Option<String>) {
    let detail = match last_error {
        Some(detail) if !detail.trim().is_empty() => detail,
        _ => return (None, None),
    };
    let reason = classify(detail);
    let text = translate(locale, reason.message_id(), &[]);
    let text = match text.is_empty() || text.starts_with('[') {
        // `translate` answers `[key]` when the catalogue is missing the entry.
        true => reason.english().to_string(),
        false => text,
    };
    (Some(reason.code().to_string()), Some(text))
}

#[cfg(test)]
mod tests {
    use super::{classify, response_fields, MailFailureReason};
    use crate::types::EmailAccountResponse;
    use botlib::i18n::Locale;

    /// The exact string the production run stored for the rejected mailbox.
    const RAW: &str = "IMAP login failed: No(No { information: \"[AUTHENTICATIONFAILED] Authentication failed\", code: None })";

    #[test]
    fn a_rejected_credential_is_auth() {
        assert_eq!(classify(RAW), MailFailureReason::Auth);
        assert_eq!(
            classify("IMAP XOAUTH2 failed: invalid bearer token"),
            MailFailureReason::Auth
        );
        assert_eq!(
            classify("SMTP authentication failed: 535 5.7.8"),
            MailFailureReason::Auth
        );
    }

    #[test]
    fn an_unreachable_host_is_connect() {
        assert_eq!(
            classify("IMAP connect failed: connection refused"),
            MailFailureReason::Connect
        );
        assert_eq!(
            classify("Timed out while connecting to the mail server"),
            MailFailureReason::Connect
        );
    }

    #[test]
    fn anything_else_is_unknown() {
        assert_eq!(
            classify("Failed to select folder: No"),
            MailFailureReason::Unknown
        );
        assert_eq!(classify(""), MailFailureReason::Unknown);
    }

    #[test]
    fn every_reason_has_a_code_a_key_and_a_plain_sentence() {
        for reason in [
            MailFailureReason::Auth,
            MailFailureReason::Connect,
            MailFailureReason::Unknown,
        ] {
            assert!(!reason.code().is_empty());
            assert!(reason.message_id().starts_with("mail-sync-reason-"));
            assert!(reason.english().ends_with('.'));
            assert!(!reason.english().contains("No("));
        }
    }

    #[test]
    fn a_healthy_account_has_no_reason_fields() {
        let (code, reason) = response_fields(None, &Locale::default());
        assert!(code.is_none());
        assert!(reason.is_none());
        let (code, reason) = response_fields(Some("   "), &Locale::default());
        assert!(code.is_none());
        assert!(reason.is_none());
    }

    #[test]
    fn the_account_payload_separates_the_summary_from_the_raw_text() {
        let (reason_code, reason) = response_fields(Some(RAW), &Locale::default());
        let account = EmailAccountResponse {
            id: "128ee943-8ec3-4f9e-adb9-216ea90b4819".to_string(),
            email: "rodriguez@example.com".to_string(),
            display_name: None,
            imap_server: "mail.example.com".to_string(),
            imap_port: 993,
            smtp_server: "mail.example.com".to_string(),
            smtp_port: 587,
            is_primary: true,
            is_active: true,
            created_at: "2026-12-02T18:20:11+00:00".to_string(),
            auth_mode: "password".to_string(),
            last_sync_at: Some("2026-12-02T18:20:11+00:00".to_string()),
            last_error: Some(RAW.to_string()),
            reason_code,
            reason,
        };
        let json = serde_json::to_string(&account)
            .unwrap_or_else(|error| format!("serialization failed: {error}"));
        let payload: serde_json::Value = serde_json::from_str(&json).unwrap_or_default();

        assert_eq!(payload["reason_code"].as_str(), Some("auth_failed"));
        let reason = payload["reason"].as_str().unwrap_or("");
        assert!(
            reason.contains("rejected the username or password"),
            "{json}"
        );
        // The renderable summary must never repeat the transport text; only
        // `last_error` keeps it, and no client renders that field.
        for leaked in ["No(No {", "information:", "AUTHENTICATIONFAILED", "code:"] {
            assert!(!reason.contains(leaked), "{leaked} leaked into {json}");
        }
        assert_eq!(payload["last_error"].as_str(), Some(RAW));
    }
}
