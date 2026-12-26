//! `delivery` — outbound mail when the mail server is not there (issue #3163).
//!
//! `POST /api/email/send` used to hand the message to SMTP and report whatever
//! the relay answered. That is fine while the relay is up and wrong the moment
//! it is not: a transient refusal (the container restarting, a 4xx "try again")
//! reached the user as a failed send, and the composed message only survived if
//! the user copy-pasted it somewhere.
//!
//! This module is the durability layer between the composer and SMTP:
//!
//! | Step | Contract |
//! |------|----------|
//! | Accept | the message is written to the spool **before** the first attempt |
//! | Send | a transient failure keeps the message queued with a growing backoff |
//! | Bounce | a permanent failure moves it to `dead/` with the reason; the caller gets an outcome, never a panic |
//! | Retry | [`drain_due`] delivers everything whose backoff has elapsed |
//!
//! Two properties matter for a turn: **`deliver` never panics and never returns
//! an error for a refused message** — a bounce is data (`DeadLettered`), not a
//! fault, because a model turn must not die because one recipient's server said
//! `550`. And the caller only sees `Err` when the *queue itself* cannot be
//! written, which is a local storage failure the composer must report.
//!
//! Idempotency is by `Message-ID`: [`MailSpool::enqueue`] returns the existing
//! entry instead of creating a second one, so a retried request (the browser
//! resending after a timeout) does not duplicate the queued message.
//!
//! The spool is one directory of `<key>.json` + `<key>.eml` files, owned by
//! `0600`/`0644` modes and written through rename, so a crash mid-write leaves
//! the previous state intact. [`spool_dir`] places it under
//! `<stack>/data/email/outbound-queue`; a cluster points every submission node
//! at the same shared volume (see `ops/runbooks/runbook-mail-outage.md`), which is what
//! keeps a queued message alive when the node that accepted it is replaced.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[path = "spool.rs"]
mod spool;
pub use spool::{MailSpool, SpoolEntry};

#[path = "router.rs"]
mod router;
pub use router::{RoutedTransport, TransportRouter};

/// Attempts a message gets before it is dead-lettered.
pub const DEFAULT_MAX_ATTEMPTS: u32 = 6;

/// First retry delay, in seconds.
pub const DEFAULT_BASE_BACKOFF_SECS: i64 = 30;

/// Ceiling of the retry delay, in seconds.
pub const DEFAULT_MAX_BACKOFF_SECS: i64 = 3_600;

/// The message as SMTP sees it: who signed it, who receives it, which id it
/// carries. The body is written next to it in the spool, never inside this
/// struct, so an envelope can be logged without its content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutboundEnvelope {
    /// `Message-ID` of the message, the idempotency key of the spool.
    pub message_id: String,
    /// Envelope sender (`from` of the SMTP transaction).
    pub from: String,
    /// Envelope recipients (`RCPT TO`), one entry each.
    pub recipients: Vec<String>,
    /// `user_email_accounts.id` of the mailbox that composed the message.
    ///
    /// A retry has to authenticate as the account that produced it, so the id
    /// travels with the spooled entry (#3298). An entry written before that
    /// change carries an empty value and the drain resolves the account by the
    /// envelope sender instead.
    #[serde(default)]
    pub account_id: String,
}

impl OutboundEnvelope {
    /// A short, log-safe label: the id and the recipient count, no addresses
    /// and no body.
    #[must_use]
    pub fn label(&self) -> String {
        format!("{} [{} recipients]", self.message_id, self.recipients.len())
    }
}

/// Why one submission did not succeed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeliveryFailure {
    /// Worth retrying: 4xx, a refused connection, a timeout, a TLS handshake
    /// that failed because the node is coming up.
    Transient(String),
    /// Not worth retrying: 5xx (unknown user, policy rejection), a rejected
    /// password, a malformed address.
    Permanent(String),
}

impl DeliveryFailure {
    /// `true` when a retry cannot help.
    #[must_use]
    pub fn is_permanent(&self) -> bool {
        matches!(self, Self::Permanent(_))
    }

    /// The reason, without the variant.
    #[must_use]
    pub fn reason(&self) -> &str {
        match self {
            Self::Transient(reason) | Self::Permanent(reason) => reason,
        }
    }

    /// Classify an SMTP reply code (RFC 5321, section 4.2.1): `4xx` is
    /// transient, `5xx` permanent, anything else is treated as transient so a
    /// misread reply is retried instead of losing the message.
    #[must_use]
    pub fn classify_code(code: u16, detail: &str) -> Self {
        if (500..=599).contains(&code) {
            Self::Permanent(detail.to_string())
        } else {
            Self::Transient(detail.to_string())
        }
    }

    /// Classify a `lettre` SMTP error.
    ///
    /// `is_permanent()` covers the `5xx` replies. `is_client()` is a local
    /// rejection (a malformed message, a refused mechanism) which no retry
    /// changes; every other kind — connection, TLS, timeout, transport
    /// shutdown, `4xx` — is transient by definition.
    #[must_use]
    pub fn classify_lettre(error: &lettre::transport::smtp::Error) -> Self {
        let detail = error.to_string();
        if error.is_permanent() || error.is_client() {
            Self::Permanent(detail)
        } else {
            Self::Transient(detail)
        }
    }
}

/// Retry budget and backoff shape of the spool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeliveryPolicy {
    /// Attempts before the message is dead-lettered.
    pub max_attempts: u32,
    /// Delay after the first failed attempt, in seconds.
    pub base_backoff_secs: i64,
    /// Ceiling of the delay, in seconds.
    pub max_backoff_secs: i64,
}

impl Default for DeliveryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: DEFAULT_MAX_ATTEMPTS,
            base_backoff_secs: DEFAULT_BASE_BACKOFF_SECS,
            max_backoff_secs: DEFAULT_MAX_BACKOFF_SECS,
        }
    }
}

impl DeliveryPolicy {
    /// Exponential backoff with a ceiling: `base * 2^(attempt-1)`, capped.
    #[must_use]
    pub fn backoff_secs(&self, attempt: u32) -> i64 {
        let base = self.base_backoff_secs.max(1);
        let cap = self.max_backoff_secs.max(base);
        let shift = attempt.saturating_sub(1).min(16);
        let factor = 1_i64.checked_shl(shift).unwrap_or(i64::MAX);
        base.saturating_mul(factor).min(cap)
    }
}

/// What happened to one message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeliveryOutcome {
    /// SMTP accepted it.
    Delivered,
    /// It is on disk and will be retried at `next_attempt_epoch`.
    Queued {
        /// Failed attempts so far.
        attempt: u32,
        /// Unix second of the next attempt.
        next_attempt_epoch: i64,
    },
    /// It was refused for good and kept for inspection with this reason.
    DeadLettered {
        /// The refusal, without credentials or message content.
        reason: String,
    },
}

impl DeliveryOutcome {
    /// The message reached the relay.
    #[must_use]
    pub fn is_delivered(&self) -> bool {
        matches!(self, Self::Delivered)
    }

    /// The message is waiting on disk.
    #[must_use]
    pub fn is_queued(&self) -> bool {
        matches!(self, Self::Queued { .. })
    }

    /// One line for a log or an API message.
    #[must_use]
    pub fn describe(&self) -> String {
        match self {
            Self::Delivered => "delivered".to_string(),
            Self::Queued {
                attempt,
                next_attempt_epoch,
            } => format!("queued after attempt {attempt}, retry at {next_attempt_epoch}"),
            Self::DeadLettered { reason } => format!("dead-lettered: {reason}"),
        }
    }
}

/// The one operation the delivery layer needs from an SMTP client.
///
/// A trait, because the failure paths are what matter and they cannot be
/// produced on demand from a real relay: the tests submit through a fake that
/// answers "connection refused" or "550" and never opens a socket.
pub trait MailTransport {
    /// Submit `raw` for `envelope`, or say why it did not work.
    fn submit(&self, envelope: &OutboundEnvelope, raw: &[u8]) -> Result<(), DeliveryFailure>;
}

/// The real submission client, adapting `lettre` to [`MailTransport`].
///
/// This is the transport a scheduled [`drain_due`] pass passes in
/// (`&SmtpSubmitter(&mailer)`), so a spooled message is retried by the same
/// code path a first attempt uses.
///
/// `send_raw` is used on purpose: the raw bytes are the ones the spool kept, so
/// a retried message is byte-identical to the first attempt and its `Message-ID`
/// (the recipient's deduplication key) does not change.
pub struct SmtpSubmitter<'a>(pub &'a lettre::SmtpTransport);

impl MailTransport for SmtpSubmitter<'_> {
    fn submit(&self, envelope: &OutboundEnvelope, raw: &[u8]) -> Result<(), DeliveryFailure> {
        use lettre::Transport;

        let from = match envelope.from.parse::<lettre::Address>() {
            Ok(address) => address,
            Err(error) => {
                return Err(DeliveryFailure::Permanent(format!(
                    "invalid envelope sender: {error}"
                )))
            }
        };
        let mut to = Vec::with_capacity(envelope.recipients.len());
        for recipient in &envelope.recipients {
            match recipient.parse::<lettre::Address>() {
                Ok(address) => to.push(address),
                Err(error) => {
                    return Err(DeliveryFailure::Permanent(format!(
                        "invalid envelope recipient: {error}"
                    )))
                }
            }
        }
        let transaction = match lettre::address::Envelope::new(Some(from), to) {
            Ok(transaction) => transaction,
            Err(error) => {
                return Err(DeliveryFailure::Permanent(format!(
                    "invalid SMTP envelope: {error}"
                )))
            }
        };
        self.0
            .send_raw(&transaction, raw)
            .map(|_response| ())
            .map_err(|error| DeliveryFailure::classify_lettre(&error))
    }
}

/// Accept the message into the spool, then attempt one submission.
///
/// The write happens first: if the process dies between the two steps, the next
/// [`drain_due`] finds the message. `Err` means the spool itself could not be
/// written, which the caller must report because nothing is stored.
pub fn deliver(
    spool: &MailSpool,
    transport: &dyn MailTransport,
    envelope: &OutboundEnvelope,
    raw: &[u8],
    policy: DeliveryPolicy,
    now_epoch: i64,
) -> Result<DeliveryOutcome, String> {
    let entry = spool.enqueue(envelope, raw, now_epoch)?;

    if entry.attempts >= policy.max_attempts {
        let reason = if entry.last_error.is_empty() {
            format!("{} attempts exhausted", entry.attempts)
        } else {
            entry.last_error.clone()
        };
        spool.dead_letter(&envelope.message_id, &reason, now_epoch)?;
        log::warn!(
            "Mail {} was dead-lettered before a new attempt: {reason}",
            envelope.label()
        );
        return Ok(DeliveryOutcome::DeadLettered { reason });
    }

    let attempt = entry.attempts.saturating_add(1);
    match transport.submit(envelope, raw) {
        Ok(()) => {
            spool.mark_delivered(&envelope.message_id)?;
            log::info!("Mail {} delivered on attempt {attempt}", envelope.label());
            Ok(DeliveryOutcome::Delivered)
        }
        Err(DeliveryFailure::Permanent(reason)) => {
            spool.dead_letter(&envelope.message_id, &reason, now_epoch)?;
            log::warn!(
                "Mail {} was refused permanently and is kept in the dead-letter \
                 directory: {reason}",
                envelope.label()
            );
            Ok(DeliveryOutcome::DeadLettered { reason })
        }
        Err(DeliveryFailure::Transient(reason)) => {
            let next_attempt_epoch = now_epoch.saturating_add(policy.backoff_secs(attempt));
            spool.record_attempt(&envelope.message_id, attempt, next_attempt_epoch, &reason)?;
            log::warn!(
                "Mail {} is queued after attempt {attempt}/{} and will retry at \
                 {next_attempt_epoch}: {reason}",
                envelope.label(),
                policy.max_attempts
            );
            Ok(DeliveryOutcome::Queued {
                attempt,
                next_attempt_epoch,
            })
        }
    }
}

/// What one [`drain_due`] pass did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DrainSummary {
    /// Messages accepted by the relay.
    pub delivered: usize,
    /// Messages moved to their next backoff window.
    pub queued: usize,
    /// Messages refused for good.
    pub dead_lettered: usize,
}

impl DrainSummary {
    /// `true` when the pass changed nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.delivered == 0 && self.queued == 0 && self.dead_lettered == 0
    }
}

/// Attempt every message whose backoff elapsed.
///
/// One failure never aborts the pass: a broken entry is dead-lettered by
/// [`deliver`] and the remaining messages still get their turn.
pub fn drain_due(
    spool: &MailSpool,
    transport: &dyn MailTransport,
    policy: DeliveryPolicy,
    now_epoch: i64,
) -> Result<DrainSummary, String> {
    let mut summary = DrainSummary::default();
    for entry in spool.due(now_epoch)? {
        let raw = match spool.raw(&entry.message_id) {
            Ok(raw) => raw,
            Err(error) => {
                log::warn!(
                    "Mail {} is in the spool without its body: {error}",
                    entry.message_id
                );
                continue;
            }
        };
        let envelope = OutboundEnvelope {
            message_id: entry.message_id.clone(),
            from: entry.from.clone(),
            recipients: entry.recipients.clone(),
            account_id: entry.account_id.clone(),
        };
        match deliver(spool, transport, &envelope, &raw, policy, now_epoch) {
            Ok(DeliveryOutcome::Delivered) => summary.delivered += 1,
            Ok(DeliveryOutcome::Queued { .. }) => summary.queued += 1,
            Ok(DeliveryOutcome::DeadLettered { .. }) => summary.dead_lettered += 1,
            Err(error) => {
                log::warn!(
                    "Mail {} could not be re-queued, it stays where it is: {error}",
                    entry.message_id
                );
            }
        }
    }
    if !summary.is_empty() {
        log::info!(
            "Mail spool pass: {} delivered, {} re-queued, {} dead-lettered",
            summary.delivered,
            summary.queued,
            summary.dead_lettered
        );
    }
    Ok(summary)
}

/// `<stack>/data/email/outbound-queue`, the spool the submission path writes to.
///
/// `BOTSERVER_STACK_PATH` is a location, not a credential, so it is read here
/// the same way `oauth::zitadel` reads it; the fallback is the development
/// stack directory next to the binary.
#[must_use]
pub fn spool_dir() -> PathBuf {
    let stack = std::env::var("BOTSERVER_STACK_PATH")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "botserver-stack".to_string());
    PathBuf::from(stack)
        .join("data")
        .join("email")
        .join("outbound-queue")
}

/// Unix seconds, the clock the spool stores.
#[must_use]
pub fn now_epoch() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[cfg(test)]
#[path = "drain_tests.rs"]
mod drain_tests;
