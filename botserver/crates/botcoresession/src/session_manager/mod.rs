pub(crate) use crate::schema::{message_history, user_sessions, users};
pub(crate) use crate::session_data::{SessionData, UserSession};
pub(crate) use botsecurity_crypto::encryption::{
    decrypt_field, derive_scope_key, encrypt_field, load_master_encryption_key,
};
pub(crate) use chrono::Utc;
pub(crate) use diesel::prelude::*;
pub(crate) use diesel::r2d2::{ConnectionManager, Pool};
pub(crate) use diesel::PgConnection;
pub(crate) use log::{trace, warn};
#[cfg(feature = "cache")]
pub(crate) use redis::Client;
pub(crate) use std::collections::{HashMap, HashSet};
pub(crate) use std::error::Error;
pub(crate) use std::sync::Arc;
pub(crate) use uuid::Uuid;

/// #3280 — shared session manager.
///
/// Previously the whole manager lived behind one process-wide
/// `tokio::sync::Mutex`, so a slow conversation-history query in one tenant
/// queued every other session's save and stream start. All methods now take
/// `&self`: persistence is per-session PostgreSQL work (independent rows) and
/// the two in-memory maps below are guarded by their own short-lived locks,
/// which are only ever held to read or replace a single entry — never across
/// I/O. See [`SessionRegistry`].
pub struct SessionManager {
    pool: Pool<ConnectionManager<PgConnection>>,
    master_key: Vec<u8>,
    state: SessionRegistry,
    branch_id: Uuid,
    #[cfg(feature = "cache")]
    redis: Option<Arc<Client>>,
}

/// In-memory session bookkeeping: which conversations the process knows about
/// and which of them are waiting for user input.
///
/// Each conversation has its own cell, so holding a conversation's state never
/// holds another conversation's: the registry-wide map lock is taken only to
/// look a cell up (or insert it) and is released before the caller touches the
/// cell. Nothing here is held across a database round trip. Poisoned locks are
/// recovered instead of panicking — a wedged map must not take the process down
/// (no-panic rule).
#[derive(Default)]
pub struct SessionRegistry {
    sessions: std::sync::Mutex<HashMap<Uuid, Arc<std::sync::Mutex<SessionData>>>>,
    waiting_for_input: std::sync::Mutex<HashSet<Uuid>>,
}

impl SessionRegistry {
    /// The per-conversation cell, created on first use. The map lock is
    /// released before the returned cell is locked by the caller.
    pub fn entry(&self, session_id: Uuid) -> Arc<std::sync::Mutex<SessionData>> {
        let mut sessions = match self.sessions.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        Arc::clone(sessions.entry(session_id).or_insert_with(|| {
            Arc::new(std::sync::Mutex::new(SessionData {
                id: session_id,
                user_id: None,
                data: String::new(),
            }))
        }))
    }

    fn waiting(&self) -> std::sync::MutexGuard<'_, HashSet<Uuid>> {
        match self.waiting_for_input.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    /// Forgets a conversation (its cell and its waiting flag).
    pub fn remove(&self, session_id: &Uuid) {
        match self.sessions.lock() {
            Ok(mut sessions) => sessions.remove(session_id),
            Err(poisoned) => poisoned.into_inner().remove(session_id),
        };
        self.waiting().remove(session_id);
    }

    /// Number of conversations cached in memory.
    pub fn active_count(&self) -> usize {
        match self.sessions.lock() {
            Ok(sessions) => sessions.len(),
            Err(poisoned) => poisoned.into_inner().len(),
        }
    }

    /// Number of conversations currently blocked on user input.
    pub fn waiting_count(&self) -> usize {
        self.waiting().len()
    }
}

impl std::fmt::Debug for SessionRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionRegistry")
            .field("sessions", &self.active_count())
            .field("waiting_for_input", &self.waiting_count())
            .finish()
    }
}

/// Whether a persisted session may be reused for `caller_user_id`.
///
/// `existing_owner` is the parsed `user_sessions.user_id` for the requested
/// id, or `None` when no such row exists (or its owner is not a UUID). Reuse
/// requires an exact owner match; a missing owner or a different owner falls
/// back to minting a new session instead of adopting someone else's
/// conversation (#3572).
///
/// Anonymous callers with no account still work: `/api/auth` gives them a
/// fresh UUID per request, so an existing owner can only match an identity the
/// same caller already holds. Otherwise the anonymous flow mints a new guest
/// session exactly as before.
pub fn session_owned_by(existing_owner: Option<Uuid>, caller_user_id: Uuid) -> bool {
    existing_owner == Some(caller_user_id)
}

#[cfg(test)]
mod ownership_tests {
    use super::session_owned_by;
    use uuid::Uuid;

    fn owner() -> Uuid {
        Uuid::from_u128(0x6f1c_2b3a_4d5e_4f60_8a7b_9c0d_1e2f_3a4b)
    }

    #[test]
    fn identical_owner_is_reusable() {
        let uuid = owner();
        assert!(session_owned_by(Some(uuid), uuid));
    }

    #[test]
    fn other_owner_is_not_reusable() {
        let other = Uuid::from_u128(1);
        assert!(!session_owned_by(Some(other), owner()));
    }

    #[test]
    fn missing_session_is_not_reusable() {
        assert!(!session_owned_by(None, owner()));
    }
}

#[cfg(test)]
mod concurrency_tests;
mod get_conversation_history;
mod session_manager;
mod with_key;

pub use with_key::org_id_for_bot;
