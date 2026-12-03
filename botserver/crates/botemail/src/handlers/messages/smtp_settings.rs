//! Honest diagnosis of the Mail app send path (#3083).
//!
//! The Mail composer used to answer "The request failed. Check your connection
//! and try again." for every cause. A half-filled `user_email_accounts` row is a
//! configuration gap, so it is reported field by field; an unusable relay names
//! the server and port that could not be reached. Only field NAMES are emitted —
//! the password value is never read, formatted or logged here.

use botlib::i18n::{translate, Locale};

use crate::models::EmailError;

/// Fields that must be filled in before a send can be attempted.
pub(crate) fn missing_account_fields(
    smtp_server: &str,
    smtp_port: i32,
    username: &str,
    password_present: bool,
) -> Vec<&'static str> {
    let mut missing = Vec::new();
    if smtp_server.trim().is_empty() {
        missing.push("smtp_server");
    }
    if !(1..=65535).contains(&smtp_port) {
        missing.push("smtp_port");
    }
    if username.trim().is_empty() {
        missing.push("username");
    }
    if !password_present {
        missing.push("password");
    }
    missing
}

/// "The mail account is not configured: set smtp_server, … in Settings › Mail."
pub(crate) fn not_configured(locale: &Locale, keys: &[&str]) -> EmailError {
    EmailError(translate(
        locale,
        "mail-ui-not-configured",
        &[("keys", &keys.join(", "))],
    ))
}

/// "Could not reach the mail server host on port N …"
pub(crate) fn unreachable(locale: &Locale, server: &str, port: i32) -> EmailError {
    let port = port.to_string();
    EmailError(translate(
        locale,
        "mail-ui-unreachable",
        &[("server", server), ("port", port.as_str())],
    ))
}

/// Classifies a transport failure: a rejected login is a `username`/`password`
/// setting, anything else is the `smtp_server`/`smtp_port` it could not reach.
pub(crate) fn delivery_failed(
    locale: &Locale,
    server: &str,
    port: i32,
    detail: &str,
) -> EmailError {
    let lower = detail.to_ascii_lowercase();
    let rejected_login = ["auth", "535", "credential"]
        .iter()
        .any(|needle| lower.contains(needle));
    if rejected_login {
        return EmailError(translate(
            locale,
            "mail-ui-auth-failed",
            &[("server", server)],
        ));
    }
    unreachable(locale, server, port)
}

/// An OAuth2 account whose token is missing needs a reconnect, not a password.
pub(crate) fn oauth_not_connected(locale: &Locale) -> EmailError {
    EmailError(translate(locale, "mail-ui-oauth-not-connected", &[]))
}

#[cfg(test)]
mod tests {
    use super::{delivery_failed, missing_account_fields};
    use botlib::i18n::Locale;

    #[test]
    fn a_complete_account_has_no_missing_field() {
        assert!(missing_account_fields("smtp.x.com", 587, "bot", true).is_empty());
    }

    #[test]
    fn every_gap_is_named() {
        assert_eq!(
            missing_account_fields("", 0, "", false),
            vec!["smtp_server", "smtp_port", "username", "password"]
        );
    }

    #[test]
    fn an_out_of_range_port_is_reported() {
        assert_eq!(
            missing_account_fields("smtp.x.com", 70000, "bot", true),
            vec!["smtp_port"]
        );
    }

    /// The classified notice must name the settings: a rejected login is an
    /// auth setting, a refused socket is the host/port. The catalogue may not be
    /// installed in a unit test, so the key id is checked when it is not.
    #[test]
    fn delivery_failures_are_classified() {
        let locale = Locale::default();
        let auth = delivery_failed(&locale, "smtp.x.com", 587, "535 5.7.8 Invalid credentials");
        let socket = delivery_failed(&locale, "smtp.x.com", 587, "connection refused");
        assert_ne!(auth.0, socket.0, "auth and socket failures must differ");
        if botlib::i18n::is_initialized() {
            assert!(auth.0.contains("smtp.x.com"), "auth: {}", auth.0);
            assert!(socket.0.contains("587"), "socket: {}", socket.0);
        } else {
            assert_eq!(auth.0, "[mail-ui-auth-failed]");
            assert_eq!(socket.0, "[mail-ui-unreachable]");
        }
    }
}
