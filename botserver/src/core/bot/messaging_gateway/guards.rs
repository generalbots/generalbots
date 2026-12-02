//! Per-chat guards for the behaviours that must not duplicate work (#3094).
//!
//! Two of them matter enough to be a guard rather than a comment: a typing
//! indicator must not be raised twice for one turn, and one turn must not
//! produce two answers on the same chat. A guard is a pure function of the
//! chat key and the turn id, so it holds no conversation state of its own.

use std::collections::HashSet;
use std::sync::Mutex;

use uuid::Uuid;

use super::session::ChatSessionKey;

pub struct TurnGuards {
    active: Mutex<HashSet<String>>,
}

impl TurnGuards {
    /// An empty guard set.
    pub fn new() -> Self {
        Self {
            active: Mutex::new(HashSet::new()),
        }
    }

    /// Raises the typing indicator for one turn. `false` when one is already
    /// active, so the adapter does not send a second one.
    pub fn begin_typing(&self, key: &ChatSessionKey, turn_id: &str) -> bool {
        let token = guard_token(key, turn_id, "typing");
        self.insert(token)
    }

    /// Lowers the typing indicator for one turn.
    pub fn end_typing(&self, key: &ChatSessionKey, turn_id: &str) {
        self.remove(&guard_token(key, turn_id, "typing"));
    }

    /// Claims the right to answer one turn. `false` when another answer is
    /// already in flight for the same turn on the same chat.
    pub fn claim_answer(&self, key: &ChatSessionKey, turn_id: &str) -> bool {
        let token = guard_token(key, turn_id, "answer");
        self.insert(token)
    }

    /// Releases the claim once the answer has been sent.
    pub fn release_answer(&self, key: &ChatSessionKey, turn_id: &str) {
        self.remove(&guard_token(key, turn_id, "answer"));
    }

    fn insert(&self, token: String) -> bool {
        self.lock().insert(token)
    }

    fn remove(&self, token: &str) {
        self.lock().remove(token);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashSet<String>> {
        match self.active.lock() {
            Ok(guard) => guard,
            Err(poisoned) => {
                botlog::safe_warn!("gateway turn guard lock was poisoned; recovering the set");
                poisoned.into_inner()
            }
        }
    }
}

impl std::fmt::Debug for TurnGuards {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let active = active_typing_count(self);
        f.debug_struct("TurnGuards")
            .field("typing_indicators", &active)
            .finish()
    }
}

impl Default for TurnGuards {
    fn default() -> Self {
        Self::new()
    }
}

/// Number of typing indicators currently active, for the published matrix.
///
/// A guard token is `{kind}:{canonical key}:{turn id}`, so the kind is the
/// prefix: counting the suffix would silently report zero live indicators.
pub fn active_typing_count(guards: &TurnGuards) -> usize {
    guards
        .lock()
        .iter()
        .filter(|token| token.starts_with("typing:"))
        .count()
}

fn guard_token(key: &ChatSessionKey, turn_id: &str, kind: &str) -> String {
    let turn = turn_id.trim();
    format!("{kind}:{}:{turn}", key.canonical())
}

/// Whether a session id is the one this chat maps to — the check a caller runs
/// before it writes into a conversation it did not open.
pub fn owns_session(key: &ChatSessionKey, session_id: Uuid) -> bool {
    key.session_id() == session_id
}
