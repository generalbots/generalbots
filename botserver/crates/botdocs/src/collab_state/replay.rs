//! #3210 — replaying a review decision that was made while the client was
//! offline, without replacing what the server did in the meantime.
//!
//! The ordinary path ([`super::operations::transition_review`]) is a
//! compare-and-swap: the caller sends the status it believes the document is in
//! plus the review version it read, and a mismatch is a 409. That is the right
//! contract for a live editor, and the wrong one for a queue: a decision taken
//! on a disconnected machine carries a `from`/`base_version` that is stale by
//! construction, so replaying it verbatim is either refused (the offline note
//! is lost) or forced through as a blind write (a peer's newer state is
//! clobbered). [`transition_review`] cannot express "apply this *intent* on top
//! of whatever the document is now", which is exactly what a reconnect needs.
//!
//! [`replay_review`] is that missing policy, and it is a merge in the only
//! sense a review state allows:
//!
//! * The **status** is rebased — the queued `to` is applied from the *current*
//!   status, so the claim is ranked against reality instead of overwriting it.
//!   A pair the transition table does not allow is refused and nothing is
//!   written; a status that already equals the target is a no-op, not a second
//!   version bump (replay is retried after a dropped connection, so it has to
//!   be idempotent).
//! * The **comment** is merged, not replaced — a note left by another reviewer
//!   on the same transition survives, and the replayed note is reported as
//!   dropped ([`ReplayOutcome::comment_kept_from`]) instead of disappearing.
//!   Only the same author's older note is superseded.
//!
//! What this cannot do is merge two *different* decisions into one status: the
//! record holds a single status, so the last legal transition wins and the
//! client keeps a refused intent queued for the owner to resolve.

use chrono::{DateTime, Utc};

use crate::access_control::Role;

use super::model::{CollabError, CollabKey, CollabRecord};
use super::review::{required_capability, ReviewState, ReviewStatus};
use super::store::{read_record, CollabStateStore};

/// What a replay did with one queued decision. Stable wire words: the client
/// branches on them to decide whether to dequeue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayCode {
    /// The queued decision was applied on top of the current state.
    Applied,
    /// The document already carries that status; nothing was written.
    AlreadyApplied,
    /// The transition table forbids `current -> queued`; nothing was written
    /// and the intent stays queued.
    IllegalTransition,
}

impl ReplayCode {
    /// Wire word used in the JSON response.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Applied => "applied",
            Self::AlreadyApplied => "already_applied",
            Self::IllegalTransition => "illegal_transition",
        }
    }
}

/// Result of replaying one queued decision.
#[derive(Debug, Clone, PartialEq)]
pub struct ReplayOutcome {
    pub code: ReplayCode,
    /// The record as it stands after the attempt (unchanged when refused).
    pub record: CollabRecord,
    /// Author whose comment was kept instead of the replayed one, when the
    /// offline note could not be written without losing a peer's note.
    pub comment_kept_from: Option<String>,
}

impl ReplayOutcome {
    /// Whether the queued decision reached the record.
    #[must_use]
    pub fn applied(&self) -> bool {
        self.code == ReplayCode::Applied
    }

    /// Whether the client should dequeue: applied, or already true on the
    /// server (a retry of a replay that landed but whose response was lost).
    #[must_use]
    pub fn settled(&self) -> bool {
        matches!(self.code, ReplayCode::Applied | ReplayCode::AlreadyApplied)
    }
}

/// Replays one queued review decision against the persisted state.
///
/// * unknown `to` word → [`CollabError::InvalidTransition`] (a client bug, not
///   a merge question)
/// * `to` not reachable from the current status → [`ReplayCode::IllegalTransition`]
/// * current status already equals `to` → [`ReplayCode::AlreadyApplied`]
/// * role missing the capability the transition requires → [`CollabError::NotPermitted`]
///
/// The caller (`author`) is the reviewer the note is attributed to.
pub async fn replay_review(
    store: &dyn CollabStateStore,
    key: &CollabKey,
    to: &str,
    comment: &str,
    author: &str,
    role: Role,
    now: DateTime<Utc>,
) -> Result<ReplayOutcome, CollabError> {
    let Some(target) = ReviewStatus::parse(to) else {
        return Err(CollabError::InvalidTransition {
            from: "offline".to_string(),
            to: to.to_string(),
        });
    };

    let mut record = read_record(store, key).await?;
    let current = record.review.status;
    if current == target {
        return Ok(ReplayOutcome {
            code: ReplayCode::AlreadyApplied,
            record,
            comment_kept_from: None,
        });
    }
    let Some(capability) = required_capability(current, target) else {
        return Ok(ReplayOutcome {
            code: ReplayCode::IllegalTransition,
            record,
            comment_kept_from: None,
        });
    };
    if !record.permissions.matrix.allows(role, capability) {
        return Err(CollabError::NotPermitted(capability.as_str()));
    }

    let (merged, kept_from) = merge_comment(&record.review, comment, author);
    record.review.apply(target, author, &merged, now);
    let bytes = record.encode()?;
    store
        .write(key, bytes)
        .await
        .map_err(CollabError::Store)?;
    Ok(ReplayOutcome {
        code: ReplayCode::Applied,
        record,
        comment_kept_from: kept_from,
    })
}

/// Merges the replayed note with the one already persisted.
///
/// Returns the text to store and, when the replayed note was dropped, the
/// author whose note was kept. A document whose review state was moved by a
/// peer must not lose that peer's note to a stale offline one.
fn merge_comment(state: &ReviewState, replayed: &str, author: &str) -> (String, Option<String>) {
    let replayed = replayed.trim();
    if replayed.is_empty() {
        return (state.comment.clone(), None);
    }
    if state.comment.trim().is_empty() || state.updated_by == author {
        return (replayed.to_string(), None);
    }
    let kept_from = if state.updated_by.trim().is_empty() {
        state.reviewer.clone()
    } else {
        state.updated_by.clone()
    };
    (state.comment.clone(), Some(kept_from))
}

#[cfg(test)]
#[path = "replay_tests.rs"]
mod replay_tests;
