//! SMTP configuration resolution for the system-generated mail paths (#3083).
//!
//! The chat `SEND MAIL` keyword does **not** use this precedence any more: it
//! sends from the signed-in user's own mailbox (`user_mailbox`, #3206). What
//! remains here is the deployment mailbox used by system notices (`SEND FILE`
//! to an e-mail recipient) and the pure parser both paths share.
//!
//! Configuration precedence is the same one the deployment mailbox uses
//! (`botcoresecrets`):
//!
//! 1. the bot's own Vault entry `secret/gbo/{bot_id}/email`,
//! 2. the deployment mailbox `secret/gbo/email`,
//! 3. the `MAIL_*` / `SMTP_*` environment variables.
//!
//! Field names are `smtp_host`, `smtp_port`, `smtp_user`, `smtp_password`,
//! `smtp_from` and the optional `smtp_tls`; a value of `none` (the Vault seed
//! default) counts as unset. Without `smtp_tls`, TLS follows the port the way
//! the Mail app derives it: 465 is implicit TLS, every other port uses
//! STARTTLS, and a loopback host talks plaintext.

use lettre::message::Mailbox;
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TlsMode {
    StartTls,
    Implicit,
    Plain,
}

/// How the SMTP submission authenticates.
///
/// A mailbox account added with `auth_mode = oauth2` carries a bearer token, not
/// a password, and the server rejects it unless `AUTHENTICATE XOAUTH2` is
/// declared explicitly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SmtpAuth {
    Password,
    Xoauth2,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SmtpConfig {
    pub(super) host: String,
    pub(super) port: u16,
    pub(super) username: String,
    pub(super) password: String,
    pub(super) from: String,
    /// Set for a per-user mailbox so a reply answers the sender's own address
    /// instead of the relay identity (#3206).
    pub(super) reply_to: Option<String>,
    pub(super) auth: SmtpAuth,
    pub(super) tls: TlsMode,
}

/// Outcome of resolving the configuration. `Missing` names every field that
/// has to be filled in, so the user is never told only "it did not work".
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum SmtpDecision {
    Configured(SmtpConfig),
    Missing(Vec<&'static str>),
}

impl SmtpDecision {
    pub(super) fn missing_keys(&self) -> &[&'static str] {
        match self {
            Self::Missing(keys) => keys,
            Self::Configured(_) => &[],
        }
    }
}

pub(super) struct Parts<'a> {
    pub(super) host: &'a str,
    pub(super) port: &'a str,
    pub(super) username: &'a str,
    pub(super) password: &'a str,
    pub(super) from: &'a str,
    pub(super) tls: &'a str,
}

fn usable(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty() && !value.eq_ignore_ascii_case("none")
}

fn is_local_host(host: &str) -> bool {
    host == "localhost" || host.starts_with("127.") || host == "::1" || host.ends_with(".local")
}

fn default_tls(host: &str, port: u16) -> TlsMode {
    if is_local_host(host) {
        TlsMode::Plain
    } else if port == 465 {
        TlsMode::Implicit
    } else {
        TlsMode::StartTls
    }
}

/// A blank port means "the submission default"; anything else must parse.
fn parse_port(raw: &str) -> Option<u16> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Some(587);
    }
    match raw.parse::<u16>() {
        Ok(port) if port > 0 => Some(port),
        _ => None,
    }
}

/// Pure decision used by the resolver and by the unit tests: no I/O, no Vault.
pub(super) fn resolve(parts: Parts<'_>) -> SmtpDecision {
    let mut missing: Vec<&'static str> = Vec::new();

    if !usable(parts.host) {
        missing.push("smtp_host");
    }
    if !usable(parts.from) || parts.from.trim().parse::<Mailbox>().is_err() {
        missing.push("smtp_from");
    }
    // An unauthenticated relay is legitimate (loopback or an IP allow-list),
    // but a user without a password is a half-filled entry: report it instead
    // of attempting an AUTH the server will reject.
    if usable(parts.username) && !usable(parts.password) {
        missing.push("smtp_password");
    }

    let port = match parse_port(parts.port) {
        Some(port) => port,
        None => {
            missing.push("smtp_port");
            587
        }
    };

    let tls = match parts.tls.trim().to_ascii_lowercase().as_str() {
        "" => default_tls(parts.host.trim(), port),
        "starttls" | "start-tls" | "submission" => TlsMode::StartTls,
        "implicit" | "wrapper" | "smtps" | "ssl" => TlsMode::Implicit,
        "none" | "plain" | "plaintext" => TlsMode::Plain,
        _ => {
            missing.push("smtp_tls");
            default_tls(parts.host.trim(), port)
        }
    };

    if !missing.is_empty() {
        return SmtpDecision::Missing(missing);
    }

    SmtpDecision::Configured(SmtpConfig {
        host: parts.host.trim().to_string(),
        port,
        username: parts.username.trim().to_string(),
        password: parts.password.to_string(),
        from: parts.from.trim().to_string(),
        reply_to: None,
        auth: SmtpAuth::Password,
        tls,
    })
}

fn field<'a>(map: &'a HashMap<String, String>, key: &str) -> &'a str {
    map.get(key).map(String::as_str).unwrap_or("")
}

/// Resolves the sender for one bot. Vault is read first (the per-bot entry,
/// then the deployment mailbox) and environment variables are the fallback
/// used by installs without Vault.
pub(super) async fn configured_for_bot(bot_id: Uuid) -> SmtpDecision {
    if let Ok(manager) = botcoresecrets::SecretsManager::get() {
        let paths = [format!("gbo/{bot_id}/email"), "gbo/email".to_string()];
        for path in paths {
            let Ok(map) = manager.get_secret(&path).await else {
                continue;
            };
            // The entry is only a candidate when it names a sender; a
            // half-filled per-bot entry must not shadow the deployment one.
            if !map.contains_key("smtp_from") {
                continue;
            }
            let decision = resolve(Parts {
                host: field(&map, "smtp_host"),
                port: field(&map, "smtp_port"),
                username: field(&map, "smtp_user"),
                password: field(&map, "smtp_password"),
                from: field(&map, "smtp_from"),
                tls: field(&map, "smtp_tls"),
            });
            if decision.missing_keys().is_empty() {
                return decision;
            }
        }
    }

    let host = env_first(&["MAIL_HOST", "SMTP_HOST", "EMAIL_SERVER"]);
    let port = env_first(&["MAIL_PORT", "SMTP_PORT", "EMAIL_PORT"]);
    let username = env_first(&["MAIL_USER", "SMTP_USER", "EMAIL_USER"]);
    // #3242 — the password is a credential: Vault `secret/gbo/email` field
    // `smtp_password`. The non-secret address fields stay on the environment.
    let password = mail_password();
    let from = env_first(&["MAIL_FROM", "SMTP_FROM", "EMAIL_FROM"]);
    let tls = env_first(&["MAIL_TLS", "SMTP_TLS", "EMAIL_TLS"]);
    resolve(Parts {
        host: &host,
        port: &port,
        username: &username,
        password: &password,
        from: &from,
        tls: &tls,
    })
}

fn env_first(names: &[&str]) -> String {
    for name in names {
        if let Ok(value) = std::env::var(name) {
            if usable(&value) {
                return value;
            }
        }
    }
    String::new()
}

/// The deployment mailbox password (#3242).
///
/// Vault only (`secret/gbo/email` field `smtp_password`); the environment is not
/// a source. A missing value leaves the relay unauthenticated, which is the same
/// outcome as before when no password was configured.
fn mail_password() -> String {
    match botcoresecrets::resolve_blocking("MAIL_PASS") {
        Ok(password) => password,
        Err(error) => {
            log::debug!("{error}");
            String::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts<'a>(
        host: &'a str,
        port: &'a str,
        username: &'a str,
        password: &'a str,
        from: &'a str,
        tls: &'a str,
    ) -> Parts<'a> {
        Parts {
            host,
            port,
            username,
            password,
            from,
            tls,
        }
    }

    #[test]
    fn a_complete_configuration_is_reported_as_configured() {
        let decision = resolve(parts(
            "smtp.example.com",
            "465",
            "bot",
            "secret",
            "a@b.com",
            "",
        ));
        match decision {
            SmtpDecision::Configured(config) => {
                assert_eq!(config.host, "smtp.example.com");
                assert_eq!(config.port, 465);
                assert_eq!(config.tls, TlsMode::Implicit);
                assert_eq!(config.username, "bot");
                assert_eq!(config.from, "a@b.com");
            }
            SmtpDecision::Missing(keys) => panic!("unexpected missing keys: {keys:?}"),
        }
    }

    #[test]
    fn the_default_port_is_the_submission_port_and_uses_starttls() {
        let decision = resolve(parts("smtp.example.com", "", "", "", "a@b.com", ""));
        assert_eq!(decision.missing_keys(), &[] as &[&str]);
        match decision {
            SmtpDecision::Configured(config) => {
                assert_eq!(config.port, 587);
                assert_eq!(config.tls, TlsMode::StartTls);
            }
            SmtpDecision::Missing(keys) => panic!("unexpected missing keys: {keys:?}"),
        }
    }

    #[test]
    fn a_loopback_host_defaults_to_plaintext() {
        let decision = resolve(parts("127.0.0.1", "587", "", "", "a@b.com", ""));
        match decision {
            SmtpDecision::Configured(config) => assert_eq!(config.tls, TlsMode::Plain),
            SmtpDecision::Missing(keys) => panic!("unexpected missing keys: {keys:?}"),
        }
    }

    #[test]
    fn an_explicit_tls_mode_wins_over_the_port() {
        let decision = resolve(parts("smtp.example.com", "587", "", "", "a@b.com", "none"));
        match decision {
            SmtpDecision::Configured(config) => assert_eq!(config.tls, TlsMode::Plain),
            SmtpDecision::Missing(keys) => panic!("unexpected missing keys: {keys:?}"),
        }
    }

    #[test]
    fn an_unknown_tls_mode_is_reported() {
        let decision = resolve(parts(
            "smtp.example.com",
            "587",
            "",
            "",
            "a@b.com",
            "opportunistic",
        ));
        assert_eq!(decision.missing_keys(), &["smtp_tls"] as &[&str]);
    }

    #[test]
    fn missing_configuration_names_every_required_key() {
        let decision = resolve(parts("", "587", "", "", "", ""));
        assert_eq!(
            decision.missing_keys(),
            &["smtp_host", "smtp_from"] as &[&str]
        );
    }

    #[test]
    fn the_vault_seed_placeholder_none_counts_as_missing() {
        let decision = resolve(parts("none", "587", "none", "none", "none", ""));
        assert_eq!(
            decision.missing_keys(),
            &["smtp_host", "smtp_from"] as &[&str]
        );
    }

    #[test]
    fn a_user_without_a_password_is_reported() {
        let decision = resolve(parts("smtp.example.com", "587", "bot", "", "a@b.com", ""));
        assert_eq!(decision.missing_keys(), &["smtp_password"] as &[&str]);
    }

    #[test]
    fn an_invalid_port_is_reported_instead_of_guessed() {
        let decision = resolve(parts("smtp.example.com", "abc", "", "", "a@b.com", ""));
        assert_eq!(decision.missing_keys(), &["smtp_port"] as &[&str]);
    }

    #[test]
    fn an_invalid_sender_is_reported_as_smtp_from() {
        let decision = resolve(parts(
            "smtp.example.com",
            "587",
            "",
            "",
            "not-an-address",
            "",
        ));
        assert_eq!(decision.missing_keys(), &["smtp_from"] as &[&str]);
    }
}

#[cfg(test)]
mod mail_secret_tests {
    use super::mail_password;

    /// The SMTP password comes from Vault, not `MAIL_PASS`.
    #[test]
    fn the_smtp_password_ignores_the_environment() {
        std::env::set_var("MAIL_PASS", "environment-owned");
        assert_ne!(mail_password(), "environment-owned");
    }
}
