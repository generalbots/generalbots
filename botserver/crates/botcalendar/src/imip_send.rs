//! Delivery of iMIP invitations through the platform's own SMTP settings.
//!
//! The configuration is the one the chat `SEND MAIL` keyword already resolves
//! (`botbasic_comms/src/keywords/send_mail/smtp_config.rs`), read here through
//! the same `botcoresecrets` manager so a calendar invitation leaves the
//! platform the way every other outbound message does:
//!
//! 1. the bot's Vault entry `secret/gbo/{bot_id}/email`,
//! 2. the deployment mailbox `secret/gbo/email`,
//! 3. the `MAIL_*` / `SMTP_*` environment variables.
//!
//! Field names are `smtp_host`, `smtp_port`, `smtp_user`, `smtp_password`,
//! `smtp_from` and the optional `smtp_tls`. A blank port means 587; TLS follows
//! the port (465 implicit, everything else STARTTLS, loopback plaintext).
//!
//! The message is `multipart/mixed`: a short `text/plain` body plus one
//! `text/calendar; method=REQUEST|CANCEL; charset=utf-8` part named
//! `invite.ics`. That is the shape Gmail, Outlook and Apple Calendar read to
//! offer Accept/Decline.

use super::*;
use lettre::message::header::{ContentDisposition, Header, HeaderName, HeaderValue};
use lettre::message::{Mailbox, MultiPart, SinglePart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{Message, SmtpTransport, Transport};
use std::time::Duration as StdDuration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TlsMode {
    StartTls,
    Implicit,
    Plain,
}

#[derive(Debug, Clone)]
pub struct SenderConfig {
    pub from: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
    pub tls: TlsMode,
}

/// `Missing` names every field that is not usable, so the caller can log what
/// to fill in instead of a generic delivery failure.
#[derive(Debug, Clone)]
pub enum SenderDecision {
    Configured(SenderConfig),
    Missing(Vec<&'static str>),
}

impl SenderDecision {
    pub fn missing(&self) -> &[&'static str] {
        match self {
            Self::Missing(fields) => fields,
            Self::Configured(_) => &[],
        }
    }
}

/// What one delivery attempt produced. `guests` stays 0 when nothing had to be
/// sent, so the caller can distinguish "no guests" from "nothing delivered".
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeliveryReport {
    pub sent: usize,
    pub failed: usize,
    pub guests: usize,
    pub reason: Option<String>,
    pub missing: Vec<&'static str>,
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

/// The pure decision, shared by the Vault path, the environment path and the
/// unit tests.
fn decide(
    host: &str,
    port: &str,
    username: &str,
    password: &str,
    from: &str,
    tls: &str,
) -> SenderDecision {
    let mut missing: Vec<&'static str> = Vec::new();
    let host = host.trim();
    let from = from.trim();

    if !usable(host) {
        missing.push("smtp_host");
    }
    if !usable(from) || from.parse::<Mailbox>().is_err() {
        missing.push("smtp_from");
    }
    // An unauthenticated relay is legitimate; a username without a password is
    // a half-filled entry and must be reported instead of attempted.
    if usable(username) && !usable(password) {
        missing.push("smtp_password");
    }
    let port = match parse_port(port) {
        Some(port) => port,
        None => {
            missing.push("smtp_port");
            587
        }
    };
    let tls = match tls.trim().to_ascii_lowercase().as_str() {
        "" => default_tls(host, port),
        "starttls" | "start-tls" | "submission" => TlsMode::StartTls,
        "implicit" | "wrapper" | "smtps" | "ssl" => TlsMode::Implicit,
        "none" | "plain" | "plaintext" => TlsMode::Plain,
        _ => {
            missing.push("smtp_tls");
            default_tls(host, port)
        }
    };

    if !missing.is_empty() {
        return SenderDecision::Missing(missing);
    }
    SenderDecision::Configured(SenderConfig {
        from: from.to_string(),
        host: host.to_string(),
        port,
        username: username.trim().to_string(),
        password: password.to_string(),
        tls,
    })
}

fn field<'a>(map: &'a std::collections::HashMap<String, String>, key: &str) -> &'a str {
    map.get(key).map(String::as_str).unwrap_or("")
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

pub fn resolve_sender_from_env() -> SenderDecision {
    decide(
        &env_first(&["MAIL_HOST", "SMTP_HOST", "EMAIL_SERVER"]),
        &env_first(&["MAIL_PORT", "SMTP_PORT", "EMAIL_PORT"]),
        &env_first(&["MAIL_USER", "SMTP_USER", "EMAIL_USER"]),
        // #3242 — the password is a credential: Vault `secret/gbo/email` field
        // `smtp_password`. The address fields stay on the environment.
        &mail_password(),
        &env_first(&["MAIL_FROM", "SMTP_FROM", "EMAIL_FROM"]),
        &env_first(&["MAIL_TLS", "SMTP_TLS", "EMAIL_TLS"]),
    )
}

/// The deployment mailbox password (#3242), Vault only.
fn mail_password() -> String {
    match botcoresecrets::resolve_blocking("MAIL_PASS") {
        Ok(password) => password,
        Err(error) => {
            log::debug!("{error}");
            String::new()
        }
    }
}

/// Resolves the outbound mailbox of one bot. Vault is authoritative; the
/// environment is the fallback used by installs without Vault.
pub async fn resolve_sender(bot_id: Uuid) -> SenderDecision {
    if let Ok(manager) = botcoresecrets::SecretsManager::get() {
        let paths = [format!("gbo/{bot_id}/email"), "gbo/email".to_string()];
        for path in paths {
            let Ok(map) = manager.get_secret(&path).await else {
                continue;
            };
            // A per-bot entry that names no sender must not shadow the
            // deployment mailbox.
            if !map.contains_key("smtp_from") {
                continue;
            }
            let decision = decide(
                field(&map, "smtp_host"),
                field(&map, "smtp_port"),
                field(&map, "smtp_user"),
                field(&map, "smtp_password"),
                field(&map, "smtp_from"),
                field(&map, "smtp_tls"),
            );
            if decision.missing().is_empty() {
                return decision;
            }
        }
    }
    resolve_sender_from_env()
}

/// `Content-Type` of the calendar part, spelled exactly as RFC 5546 §6.2 and
/// the mail clients expect. `lettre`'s `ContentType` normalises the parameter
/// (`method=request`), so the header is emitted verbatim; the value is a
/// fixed ASCII string, never user input.
#[derive(Clone)]
struct CalendarContentType(String);

impl Header for CalendarContentType {
    fn name() -> HeaderName {
        HeaderName::new_from_ascii_str("Content-Type")
    }

    fn parse(value: &str) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        Ok(Self(value.to_string()))
    }

    fn display(&self) -> HeaderValue {
        HeaderValue::dangerous_new_pre_encoded(Self::name(), self.0.clone(), self.0.clone())
    }
}

/// Builds the complete message for one guest.
pub fn build_message(invite: &Invite, to: &str) -> Result<Message, String> {
    let from: Mailbox = invite
        .organizer
        .display()
        .parse()
        .map_err(|error| format!("invalid organizer address: {error}"))?;
    let recipient: Mailbox = to
        .parse()
        .map_err(|error| format!("invalid recipient {to}: {error}"))?;

    let calendar_part = SinglePart::builder()
        .header(CalendarContentType(invite.mime_type().to_string()))
        .header(ContentDisposition::attachment(invite.filename()))
        .body(invite.ical());

    Message::builder()
        .from(from)
        .to(recipient)
        .subject(invite.subject())
        .multipart(
            MultiPart::mixed()
                .singlepart(SinglePart::plain(invite.body()))
                .singlepart(calendar_part),
        )
        .map_err(|error| format!("message build failed: {error}"))
}

fn transport(sender: &SenderConfig) -> Result<SmtpTransport, String> {
    let builder = match sender.tls {
        TlsMode::Plain => SmtpTransport::builder_dangerous(&sender.host),
        TlsMode::Implicit => SmtpTransport::relay(&sender.host)
            .map_err(|error| format!("SMTP relay rejected: {error}"))?,
        TlsMode::StartTls => SmtpTransport::starttls_relay(&sender.host)
            .map_err(|error| format!("SMTP STARTTLS rejected: {error}"))?,
    };
    let mut builder = builder
        .port(sender.port)
        .timeout(Some(StdDuration::from_secs(20)));
    if !sender.username.is_empty() {
        builder = builder.credentials(Credentials::new(
            sender.username.clone(),
            sender.password.clone(),
        ));
    }
    Ok(builder.build())
}

/// Sends one email per guest over a single transport. Blocking by design: the
/// async caller hands it to `spawn_blocking`.
fn send_batch(sender: &SenderConfig, invite: &Invite) -> Result<(usize, usize), String> {
    let mailer = transport(sender)?;
    let mut sent = 0usize;
    let mut failed = 0usize;
    for guest in &invite.guests {
        match build_message(invite, guest) {
            Ok(message) => match mailer.send(&message) {
                Ok(_) => sent += 1,
                Err(error) => {
                    log::warn!("Calendar invite to {guest} failed: {error}");
                    failed += 1;
                }
            },
            Err(error) => {
                log::warn!("Calendar invite to {guest} could not be built: {error}");
                failed += 1;
            }
        }
    }
    Ok((sent, failed))
}

/// Delivers a draft: resolves the sender, settles the organizer address and
/// emails every guest. Never panics; every failure becomes a report reason.
pub async fn deliver(draft: &InviteDraft, bot_id: Uuid) -> DeliveryReport {
    let guests = draft.guests.len();
    if guests == 0 {
        return DeliveryReport {
            reason: Some("no_guests".to_string()),
            ..DeliveryReport::default()
        };
    }

    let sender = match resolve_sender(bot_id).await {
        SenderDecision::Configured(sender) => sender,
        SenderDecision::Missing(missing) => {
            log::warn!(
                "Calendar invites for bot {bot_id} not sent: SMTP settings missing ({})",
                missing.join(", ")
            );
            return DeliveryReport {
                guests,
                reason: Some("smtp_not_configured".to_string()),
                missing,
                ..DeliveryReport::default()
            };
        }
    };

    let organizer = match draft
        .organizer
        .clone()
        .or_else(|| Organizer::from_header(&sender.from))
    {
        Some(organizer) => organizer,
        None => {
            log::warn!(
                "Calendar invites for bot {bot_id} not sent: no usable organizer address (smtp_from = {:?})",
                sender.from
            );
            return DeliveryReport {
                guests,
                reason: Some("no_organizer".to_string()),
                ..DeliveryReport::default()
            };
        }
    };

    let invite = draft.ready(organizer);
    match tokio::task::spawn_blocking(move || send_batch(&sender, &invite)).await {
        Ok(Ok((sent, failed))) => DeliveryReport {
            sent,
            failed,
            guests,
            reason: None,
            missing: Vec::new(),
        },
        Ok(Err(error)) => {
            log::warn!("Calendar invite transport failed for bot {bot_id}: {error}");
            DeliveryReport {
                sent: 0,
                failed: guests,
                guests,
                reason: Some("delivery_failed".to_string()),
                missing: Vec::new(),
            }
        }
        Err(error) => {
            log::warn!("Calendar invite task failed for bot {bot_id}: {error}");
            DeliveryReport {
                sent: 0,
                failed: guests,
                guests,
                reason: Some("task_failed".to_string()),
                missing: Vec::new(),
            }
        }
    }
}

#[cfg(test)]
#[path = "imip_send_tests.rs"]
mod imip_send_tests;

#[cfg(test)]
mod mail_secret_tests {
    use super::mail_password;

    /// The calendar sender password comes from Vault, not `MAIL_PASS`.
    #[test]
    fn the_imip_password_ignores_the_environment() {
        std::env::set_var("MAIL_PASS", "environment-owned");
        assert_ne!(mail_password(), "environment-owned");
    }
}
