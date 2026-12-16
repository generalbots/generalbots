//! #3805 — deliver a composed message at a chosen instant.
//!
//! The composer offers "Send later"; this module is the server half of that
//! promise. A scheduled message is **not** handed to SMTP when it is accepted:
//! it is stored in `scheduled_emails` (the durable table that already carried
//! the message, instant and status) and a background poller delivers it when
//! the instant arrives, through the same path an immediate send uses.
//!
//! The two properties that matter:
//!
//! * **One claim per job.** [`ScheduleStore::claim_due`] marks a row with
//!   `claimed_at`/`claimed_by` in a single `UPDATE … WHERE … FOR UPDATE SKIP
//!   LOCKED` statement, so two workers polling at the same time cannot both
//!   pick it up. A cancelled job is never claimable.
//! * **The send path is shared.** The worker builds a
//!   [`crate::types::SendEmailRequest`] from
//!   the stored row and calls `handlers::messages::deliver_request`, the same
//!   function `POST /api/email/send` calls, so signatures, tracking, the Sent
//!   copy and spooling behave identically.
//!
//! The outbound spool (`delivery`) is not a scheduling queue: it holds the raw
//! bytes of messages already accepted for immediate delivery while the relay is
//! down. It stays untouched here.
//!
//! Delivery is at-least-once across a crash between the SMTP hand-off and
//! `mark_sent`: a stale claim is retried after [`CLAIM_TIMEOUT_MINUTES`]. That
//! is the same window a real mail server leaves; the worker itself never sends
//! a live job twice.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

mod pg_store;
#[cfg(test)]
mod tests;
mod worker;

pub use worker::spawn;

pub(crate) use pg_store::PgScheduleStore;

/// How many due jobs one poll pass claims at most.
pub(crate) const CLAIM_BATCH: i64 = 20;

/// How often the poller looks for due jobs, in seconds.
pub(crate) const TICK_SECONDS: u64 = 30;

/// The first pass waits so boot work is not competing with delivery.
const FIRST_DELAY_SECONDS: u64 = 10;

/// A job whose worker died mid-send is reclaimable after this long.
pub(crate) const CLAIM_TIMEOUT_MINUTES: i32 = 15;

/// The stored state a worker needs to rebuild the send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduledJob {
    pub id: Uuid,
    pub user_id: Uuid,
    pub account_id: Uuid,
    pub to: String,
    pub cc: Option<String>,
    pub bcc: Option<String>,
    pub subject: String,
    /// The message body in its original format.
    pub body: String,
    pub is_html: bool,
    /// `serde_json` array of [`crate::types::EmailAttachment`].
    pub attachments_json: String,
    pub in_reply_to: Option<String>,
    pub references: Option<String>,
    pub track_opens: bool,
    pub tracking_disclosure: bool,
    pub notify_opens: bool,
    /// Attempt count for this delivery, including the claim that produced it.
    pub attempts: i32,
}

/// A message accepted for a future instant, as `POST /api/email/schedule` sees
/// it. `branch_id`/`bot_id` are resolved from the caller's workspace at insert
/// time, not sent by the browser.
#[derive(Debug, Clone)]
pub(crate) struct NewScheduledEmail {
    pub user_id: Uuid,
    pub account_id: Uuid,
    pub to: String,
    pub cc: Option<String>,
    pub bcc: Option<String>,
    pub subject: String,
    pub body: String,
    pub is_html: bool,
    pub attachments_json: String,
    pub in_reply_to: Option<String>,
    pub references: Option<String>,
    pub track_opens: bool,
    pub tracking_disclosure: bool,
    pub notify_opens: bool,
    pub scheduled_at: DateTime<Utc>,
}

/// What the API returns after accepting or cancelling a schedule. The UI only
/// checks the HTTP status, but a stable body keeps the endpoint usable from the
/// API catalog and the tests.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ScheduleReceipt {
    pub id: Uuid,
    pub scheduled_at: Option<DateTime<Utc>>,
    pub status: String,
}

/// The persistence side of scheduling. Split from the poller so the claim
/// semantics can be exercised offline (see the tests in this module) without a
/// database.
pub trait ScheduleStore {
    /// Atomically claim every job that is due at `now`, up to `limit`.
    fn claim_due(&self, now: DateTime<Utc>, limit: i64) -> Result<Vec<ScheduledJob>, String>;

    /// Record a successful hand-off.
    fn mark_sent(&self, id: Uuid, now: DateTime<Utc>) -> Result<(), String>;

    /// Record a failed hand-off and the reason.
    fn mark_failed(&self, id: Uuid, error: &str) -> Result<(), String>;

    /// Cancel `id` for its owner. `Ok(false)` means it was not cancellable
    /// (already sent, already running, or not the caller's).
    fn cancel(&self, id: Uuid, user_id: Uuid) -> Result<bool, String>;
}

/// The send side of scheduling, so tests can count deliveries without SMTP.
#[async_trait]
pub trait ScheduleSender {
    async fn send(&self, job: &ScheduledJob) -> Result<(), String>;
}

/// One poll pass: claim what is due, deliver each job, record the outcome.
///
/// Returns how many messages were accepted by the send path. A single failure
/// never aborts the pass — the job is marked failed and the rest still run.
pub async fn run_due_once<S, D>(
    store: &S,
    sender: &D,
    now: DateTime<Utc>,
    limit: i64,
) -> Result<usize, String>
where
    S: ScheduleStore + Sync,
    D: ScheduleSender + Sync,
{
    let jobs = store.claim_due(now, limit)?;
    let mut delivered = 0usize;
    for job in jobs {
        match sender.send(&job).await {
            Ok(()) => {
                if let Err(error) = store.mark_sent(job.id, Utc::now()) {
                    log::warn!(
                        "Scheduled mail {} was delivered but could not be marked sent: {error}",
                        job.id
                    );
                } else {
                    delivered += 1;
                }
            }
            Err(error) => {
                log::warn!("Scheduled mail {} failed: {error}", job.id);
                if let Err(record_error) = store.mark_failed(job.id, &error) {
                    log::warn!(
                        "Scheduled mail {} failed and the outcome could not be stored: \
                         {record_error}",
                        job.id
                    );
                }
            }
        }
    }
    Ok(delivered)
}

/// Parse the `scheduled_at` the composer sends and refuse an instant that is
/// not in the future. A time in the past (or "now") would otherwise be claimed
/// by the next poll and go out immediately, which is the exact behaviour
/// scheduling exists to avoid.
pub fn parse_scheduled_at(raw: &str, now: DateTime<Utc>) -> Result<DateTime<Utc>, String> {
    let value = raw.trim();
    if value.is_empty() {
        return Err("scheduled_at is required".to_string());
    }
    let parsed = DateTime::parse_from_rfc3339(value)
        .map_err(|_| "scheduled_at must be an ISO-8601 UTC instant".to_string())?;
    let instant = parsed.with_timezone(&Utc);
    if instant <= now {
        return Err("scheduled_at must be in the future".to_string());
    }
    Ok(instant)
}
