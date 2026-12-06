pub(crate) use crate::schema::{message_history, user_sessions, users};
pub(crate) use crate::session_data::{SessionData, UserSession};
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
pub(crate) use botsecurity_crypto::encryption::{encrypt_field, decrypt_field, derive_scope_key, load_master_encryption_key};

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

#[cfg(test)]
mod concurrency_tests;
mod session_manager;
mod with_key;
mod get_conversation_history;

pub use with_key::org_id_for_bot;
