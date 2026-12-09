//! #3154 — the audit trail of directory writes.
//!
//! Every provisioning/offboarding/lifecycle call changes the customer's
//! identity provider. Those writes used to leave nothing behind: no log line
//! an operator could grep later, nothing the status endpoint could report.
//!
//! Two things happen on every record: one structured log line
//! (`directory_write action=… actor=… target=… outcome=…`) and one entry in a
//! bounded in-process ring, which `GET /api/directory/status` returns as the
//! `recent_writes` array.
//!
//! The ring is **not** durable on purpose: there is no `directory_audit_log`
//! table in the schema, and inventing one from this crate would smuggle a
//! migration into a bug fix. The DELETE + shape this needs is spelled out in
//! the issue report so the durable sink can be added deliberately. Nothing
//! sensitive is recorded — no tokens, no passwords, no secrets; a machine-user
//! secret is only ever reported as "issued" for a credential id.

use once_cell::sync::Lazy;
use serde::Serialize;
use std::collections::VecDeque;
use std::sync::Mutex;

/// How many writes the ring keeps. The status endpoint returns the newest
/// first; older entries are dropped, never persisted.
const MAX_RECENT: usize = 200;

/// What the ring keeps about one write.
#[derive(Debug, Clone, Serialize)]
pub struct DirectoryWrite {
    /// RFC 3339 timestamp, in UTC.
    pub at: String,
    /// Short operation name (`deactivate_user`, `offboard_user`, …).
    pub action: String,
    /// Who asked. The authenticated principal's id or email; `system` for
    /// background work.
    pub actor: String,
    /// The directory user or group the write targeted.
    pub target: String,
    /// `ok` or `failed: <reason>`.
    pub outcome: String,
}

static RECENT_WRITES: Lazy<Mutex<VecDeque<DirectoryWrite>>> =
    Lazy::new(|| Mutex::new(VecDeque::with_capacity(MAX_RECENT)));

/// Takes the ring lock without ever panicking on a poisoned mutex: an audit
/// record must not be able to abort the process or a request.
fn ring() -> std::sync::MutexGuard<'static, VecDeque<DirectoryWrite>> {
    match RECENT_WRITES.lock() {
        Ok(guard) => guard,
        Err(poisoned) => {
            log::error!("directory audit ring was poisoned; recovering the buffer");
            poisoned.into_inner()
        }
    }
}

/// Records one directory write. `outcome` is free text so a failure can carry
/// the provider's refusal message (it never carries a secret).
pub fn record(action: &str, actor: &str, target: &str, outcome: &str) {
    let entry = DirectoryWrite {
        at: chrono::Utc::now().to_rfc3339(),
        action: action.to_string(),
        actor: sanitize(actor),
        target: sanitize(target),
        outcome: sanitize(outcome),
    };
    botlog::safe_info!(
        "directory_write action={} actor={} target={} outcome={}",
        entry.action,
        entry.actor,
        entry.target,
        entry.outcome
    );
    let mut guard = ring();
    if guard.len() >= MAX_RECENT {
        guard.pop_front();
    }
    guard.push_back(entry);
}

/// The newest `limit` writes, newest first.
pub fn recent(limit: usize) -> Vec<DirectoryWrite> {
    let guard = ring();
    guard.iter().rev().take(limit).cloned().collect()
}

/// How many writes the ring currently holds.
pub fn count() -> usize {
    ring().len()
}

/// Keeps one record on one line and out of log-forging territory: control
/// characters (newlines especially) are replaced before anything is logged.
fn sanitize(raw: &str) -> String {
    raw.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(512)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_lands_in_the_ring_newest_first() {
        let before = count();
        record("test_action", "admin@example.com", "42", "ok");
        record("test_action", "admin@example.com", "43", "failed: refused");
        let recent_writes = recent(2);
        assert_eq!(recent_writes.len(), 2);
        assert_eq!(recent_writes[0].target, "43");
        assert_eq!(recent_writes[1].target, "42");
        assert!(count() >= before);
    }

    #[test]
    fn control_characters_are_neutralised() {
        assert_eq!(sanitize("a\nb\tc"), "a b c");
    }

    #[test]
    fn the_ring_never_grows_past_its_bound() {
        for index in 0..(MAX_RECENT + 25) {
            record("bound_test", "system", &index.to_string(), "ok");
        }
        assert!(count() <= MAX_RECENT, "ring holds {}", count());
    }
}
