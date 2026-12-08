//! `GET /api/email/queue` — what the outbound spool is still holding (#3298).
//!
//! The Mail composer answers "Email sent" for a message the relay accepted and
//! for one the spool kept (#3163), so "queued" used to be visible only in the
//! log. The Mail app renders each message's waiting time from this route: it is
//! the seam that makes the queue observable instead of hopeful.
//!
//! Scope: an entry belongs to the caller when its `account_id` is one of their
//! mailboxes, or — for an entry accepted before #3298, which carries no
//! `account_id` — when its envelope sender is one of their addresses. The same
//! resolution the drain uses (`spool_drain::AccountRouter`) is applied per user,
//! and nothing is matched by message id alone, so another mailbox's queue is
//! never listed.
//!
//! Failure is typed on purpose: an unreadable spool answers `503
//! queue_unreadable`, never an empty list. "Nothing is queued" and "the queue
//! cannot be read" must not look the same to the person waiting for the mail —
//! that is exactly the lie a paused drain would tell.

use super::*;
use crate::delivery::{now_epoch, spool_dir, MailSpool, SpoolEntry};
use crate::models::DbPool;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::Serialize;

/// One spooled message as the UI needs it.
#[derive(Debug, Clone, Serialize)]
pub struct QueueEntry {
    pub message_id: String,
    /// Empty on an entry accepted before #3298.
    pub account_id: String,
    pub recipients: Vec<String>,
    pub attempts: u32,
    /// Unix second the message entered the spool — the age a person reads.
    pub created_epoch: i64,
    /// Unix second of the next attempt (`0` once dead-lettered).
    pub next_attempt_epoch: i64,
    pub last_error: String,
}

impl QueueEntry {
    fn of(entry: &SpoolEntry) -> Self {
        Self {
            message_id: entry.message_id.clone(),
            account_id: entry.account_id.clone(),
            recipients: entry.recipients.clone(),
            attempts: entry.attempts,
            created_epoch: entry.created_epoch,
            next_attempt_epoch: entry.next_attempt_epoch,
            last_error: entry.last_error.clone(),
        }
    }
}

/// The queue of one caller, stamped with the clock the ages are measured by.
#[derive(Debug, Clone, Serialize)]
pub struct QueueSnapshot {
    /// The server's "now": the client computes age and wait against it, so the
    /// countdown never runs ahead of the spool it describes.
    pub now: i64,
    pub queued: Vec<QueueEntry>,
    pub dead: Vec<QueueEntry>,
}

/// The mail identities a caller may see the queue of.
#[derive(Debug, Clone)]
pub(crate) struct ViewerScope {
    account_ids: Vec<Uuid>,
    addresses: Vec<String>,
}

impl ViewerScope {
    pub(crate) fn new(account_ids: Vec<Uuid>, addresses: Vec<String>) -> Self {
        Self {
            account_ids,
            addresses,
        }
    }

    fn owns(&self, entry: &SpoolEntry) -> bool {
        match Uuid::parse_str(entry.account_id.trim()) {
            Ok(id) => self.account_ids.contains(&id),
            // A pre-#3298 entry carries no account id; the sender is the only
            // identity it has, so it must match one of the caller's addresses.
            Err(_) => self
                .addresses
                .iter()
                .any(|address| address.eq_ignore_ascii_case(entry.from.trim())),
        }
    }
}

/// Why the queue could not be described.
#[derive(Debug)]
pub enum QueueStatusError {
    /// No usable session.
    Unauthorized,
    /// The caller's mailboxes could not be listed, so the scope is unknown.
    Scope(String),
    /// The spool exists but cannot be read.
    Unreadable(String),
}

impl QueueStatusError {
    fn code(&self) -> &'static str {
        match self {
            Self::Unauthorized => "authentication_required",
            Self::Scope(_) => "queue_scope_unavailable",
            Self::Unreadable(_) => "queue_unreadable",
        }
    }
}

impl IntoResponse for QueueStatusError {
    fn into_response(self) -> Response {
        let status = match &self {
            Self::Unauthorized => StatusCode::UNAUTHORIZED,
            Self::Scope(_) | Self::Unreadable(_) => StatusCode::SERVICE_UNAVAILABLE,
        };
        // The detail names local paths and addresses: it goes to the log only.
        match &self {
            Self::Unauthorized => log::debug!("Mail queue status: no session"),
            Self::Scope(error) => log::error!("Mail queue status: scope unavailable: {error}"),
            Self::Unreadable(error) => log::error!("Mail queue status: spool unreadable: {error}"),
        }
        let message = match &self {
            Self::Unauthorized => "Sign in to read the outbound mail queue.",
            Self::Scope(_) | Self::Unreadable(_) => {
                "The outbound mail queue could not be read right now."
            }
        };
        let body = serde_json::json!({
            "success": false,
            "error_code": self.code(),
            "message": message,
        });
        (status, Json(body)).into_response()
    }
}

/// The caller's queue, built from the spool and their mail identities.
///
/// Pure and blocking (it lists two directories), so the handler calls it inside
/// `spawn_blocking` and the tests call it directly.
pub(crate) fn snapshot(
    spool: &MailSpool,
    now_epoch: i64,
    scope: &ViewerScope,
) -> Result<QueueSnapshot, QueueStatusError> {
    let queued = spool.entries().map_err(QueueStatusError::Unreadable)?;
    let dead = spool.dead_entries().map_err(QueueStatusError::Unreadable)?;
    Ok(QueueSnapshot {
        now: now_epoch,
        queued: visible(queued, scope),
        dead: visible(dead, scope),
    })
}

fn visible(entries: Vec<SpoolEntry>, scope: &ViewerScope) -> Vec<QueueEntry> {
    // `entries()`/`dead_entries()` already sort by `next_attempt_epoch`, so the
    // oldest failure comes first and filtering keeps that order.
    entries
        .into_iter()
        .filter(|entry| scope.owns(entry))
        .map(|entry| QueueEntry::of(&entry))
        .collect()
}

#[derive(diesel::QueryableByName)]
struct ScopeRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    email: String,
}

/// The caller's mailboxes: every address is an identity the spool may carry.
///
/// Inactive accounts are included on purpose: a message queued before the
/// mailbox was disabled is still the owner's to see (and to triage).
fn load_scope(pool: &DbPool, user_id: Uuid) -> Result<ViewerScope, QueueStatusError> {
    let mut conn = pool
        .get()
        .map_err(|error| QueueStatusError::Scope(format!("database pool unavailable: {error}")))?;
    let rows = diesel::sql_query("SELECT id, email FROM user_email_accounts WHERE user_id = $1")
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .load::<ScopeRow>(&mut conn)
        .map_err(|error| QueueStatusError::Scope(format!("mail accounts query failed: {error}")))?;
    let account_ids = rows.iter().map(|row| row.id).collect();
    let addresses = rows.into_iter().map(|row| row.email).collect();
    Ok(ViewerScope::new(account_ids, addresses))
}

/// `GET /api/email/queue` — the caller's queued and dead-lettered messages.
pub async fn queue_status(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<ApiResponse<QueueSnapshot>>, QueueStatusError> {
    let user_id = extract_user_from_session(&headers).map_err(|error| {
        log::warn!("Mail queue status: {error}");
        QueueStatusError::Unauthorized
    })?;

    let pool = state.pool.clone();
    let scope = tokio::task::spawn_blocking(move || load_scope(&pool, user_id))
        .await
        .map_err(|error| QueueStatusError::Scope(format!("scope task failed: {error}")))??;

    let spool = MailSpool::new(spool_dir());
    let now = now_epoch();
    let answer = tokio::task::spawn_blocking(move || snapshot(&spool, now, &scope))
        .await
        .map_err(|error| QueueStatusError::Unreadable(format!("queue task failed: {error}")))??;

    Ok(Json(ApiResponse {
        success: true,
        data: Some(answer),
        message: None,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::delivery::OutboundEnvelope;
    use axum::http::StatusCode;
    use axum::response::IntoResponse;

    const ACCOUNT_A: &str = "11111111-1111-1111-1111-111111111111";
    const ACCOUNT_B: &str = "22222222-2222-2222-2222-222222222222";
    const NOW: i64 = 1_764_000_000;

    fn spool() -> (tempfile::TempDir, MailSpool) {
        let dir = tempfile::tempdir().expect("temp dir");
        let spool = MailSpool::new(dir.path().join("outbound-queue"));
        (dir, spool)
    }

    fn envelope(message_id: &str, account_id: &str, from: &str) -> OutboundEnvelope {
        OutboundEnvelope {
            message_id: message_id.to_string(),
            from: from.to_string(),
            recipients: vec!["bob@example.test".to_string()],
            account_id: account_id.to_string(),
        }
    }

    fn account_a_scope() -> ViewerScope {
        ViewerScope::new(
            vec![Uuid::parse_str(ACCOUNT_A).expect("account a")],
            vec!["alice@example.test".to_string()],
        )
    }

    #[test]
    fn a_queued_entry_appears_with_its_future_next_attempt() {
        let (_dir, spool) = spool();
        let queued = envelope("<fresh@example.test>", ACCOUNT_A, "alice@example.test");
        spool
            .enqueue(&queued, b"raw body", NOW)
            .expect("the spool is writable");
        // A backoff in the future: the message is not *due*, but it is queued,
        // and a paused drain must not hide it.
        spool
            .record_attempt("<fresh@example.test>", 1, NOW + 120, "connection refused")
            .expect("the entry is recorded");

        let snapshot = snapshot(&spool, NOW, &account_a_scope()).expect("the queue is readable");

        assert_eq!(snapshot.now, NOW, "the snapshot carries the clock it used");
        assert_eq!(snapshot.queued.len(), 1);
        let entry = &snapshot.queued[0];
        assert_eq!(entry.message_id, "<fresh@example.test>");
        assert_eq!(entry.account_id, ACCOUNT_A);
        assert_eq!(entry.recipients, vec!["bob@example.test".to_string()]);
        assert_eq!(entry.attempts, 1);
        assert_eq!(entry.created_epoch, NOW);
        assert_eq!(
            entry.next_attempt_epoch,
            NOW + 120,
            "the future retry is reported as stored, not filtered by dueness"
        );
        assert_eq!(entry.last_error, "connection refused");
        assert!(snapshot.dead.is_empty());
    }

    #[test]
    fn a_dead_letter_appears_with_its_reason() {
        let (_dir, spool) = spool();
        let refused = envelope("<gone@example.test>", ACCOUNT_A, "alice@example.test");
        spool
            .enqueue(&refused, b"raw body", NOW)
            .expect("the spool is writable");
        spool
            .dead_letter("<gone@example.test>", "550 5.1.1 unknown user", NOW + 30)
            .expect("the refusal is recorded");

        let snapshot =
            snapshot(&spool, NOW + 60, &account_a_scope()).expect("the queue is readable");

        assert!(snapshot.queued.is_empty(), "a dead letter is not queued");
        assert_eq!(snapshot.dead.len(), 1);
        assert_eq!(snapshot.dead[0].message_id, "<gone@example.test>");
        assert_eq!(snapshot.dead[0].last_error, "550 5.1.1 unknown user");
        assert_eq!(snapshot.dead[0].attempts, 0);
    }

    #[test]
    fn another_account_queue_is_not_listed() {
        let (_dir, spool) = spool();
        let mine = envelope("<mine@example.test>", ACCOUNT_A, "alice@example.test");
        let legacy = envelope("<legacy@example.test>", "", "alice@example.test");
        let stranger = envelope("<theirs@example.test>", ACCOUNT_B, "bob@example.test");
        let orphan = envelope("<orphan@example.test>", "", "mallory@example.test");
        for message in [&mine, &legacy, &stranger, &orphan] {
            spool
                .enqueue(message, b"raw body", NOW)
                .expect("the spool is writable");
        }
        spool
            .dead_letter("<theirs@example.test>", "550 5.7.1 blocked", NOW)
            .expect("the refusal is recorded");

        let snapshot = snapshot(&spool, NOW, &account_a_scope()).expect("the queue is readable");

        let mut ids: Vec<&str> = snapshot
            .queued
            .iter()
            .map(|entry| entry.message_id.as_str())
            .collect();
        ids.sort_unstable();
        assert_eq!(
            ids,
            vec!["<legacy@example.test>", "<mine@example.test>"],
            "only the caller's mailbox and their pre-#3298 sender are listed"
        );
        assert!(
            snapshot.dead.is_empty(),
            "a dead letter of another account is not listed, not even its count"
        );
    }

    #[test]
    fn entries_are_ordered_by_their_next_attempt() {
        let (_dir, spool) = spool();
        let later = envelope("<later@example.test>", ACCOUNT_A, "alice@example.test");
        let sooner = envelope("<sooner@example.test>", ACCOUNT_A, "alice@example.test");
        for message in [&later, &sooner] {
            spool
                .enqueue(message, b"raw body", NOW - 300)
                .expect("the spool is writable");
        }
        spool
            .record_attempt("<later@example.test>", 2, NOW + 600, "timeout")
            .expect("the entry is recorded");
        spool
            .record_attempt("<sooner@example.test>", 1, NOW + 60, "refused")
            .expect("the entry is recorded");

        let snapshot = snapshot(&spool, NOW, &account_a_scope()).expect("the queue is readable");
        let ids: Vec<&str> = snapshot
            .queued
            .iter()
            .map(|entry| entry.message_id.as_str())
            .collect();
        assert_eq!(
            ids,
            vec!["<sooner@example.test>", "<later@example.test>"],
            "the next retry comes first"
        );
    }

    #[test]
    fn an_unreadable_spool_is_a_typed_error_not_an_empty_queue() {
        let dir = tempfile::tempdir().expect("temp dir");
        let root = dir.path().join("outbound-queue");
        std::fs::create_dir_all(&root).expect("spool root");
        // A regular file where the queue directory belongs: `read_dir` fails
        // with ENOTDIR on every platform, root or not.
        std::fs::write(root.join("queue"), b"not a directory").expect("the queue file");

        let error = snapshot(&MailSpool::new(&root), NOW, &account_a_scope())
            .expect_err("an unreadable queue is a failure, not an empty list");

        assert_eq!(error.code(), "queue_unreadable");
        let response = error.into_response();
        assert_eq!(
            response.status(),
            StatusCode::SERVICE_UNAVAILABLE,
            "the client is told the queue is unavailable, not that it is empty"
        );
    }

    #[test]
    fn a_spool_that_was_never_written_is_an_empty_queue() {
        let (_dir, spool) = spool();
        let snapshot = snapshot(&spool, NOW, &account_a_scope()).expect("an absent spool is empty");
        assert!(snapshot.queued.is_empty());
        assert!(snapshot.dead.is_empty());
        assert_eq!(snapshot.now, NOW);
    }
}
