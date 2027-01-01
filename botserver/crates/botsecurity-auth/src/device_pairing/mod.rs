//! Short-lived pairing codes generated from an already signed-in page (#4638).
//!
//! Two flows share the same single-use code store:
//! * `Login` lets a signed-in page authorize another browser/device to sign in.
//! * `FreeAi` lets a signed-in page pair the browser extension (Free AI router).
//!
//! Only the normalized code is kept in memory; it is consumed on first claim,
//! expires after [`CODE_TTL_SECS`] and each person holds at most one active code
//! per purpose. The deterministic fixture lives in [`fixture`].

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub mod fixture;
pub mod postgres;

pub use postgres::{
    active_pairing, cancel_pairings, claim_pairing, create_pairing, deny_pairing, grant_is_revoked,
    hash_pairing_code, hash_token, list_grants, record_grant, revoke_grant, revoke_grants,
    touch_grant, ActivePairing, DeviceGrant, IssuedPairing,
};

/// Pairing codes live for ten minutes.
pub const CODE_TTL_SECS: i64 = 10 * 60;

/// Current wall-clock second used by the process-wide store.
pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

/// Purpose of a pairing code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PairingKind {
    Login,
    FreeAi,
}

impl PairingKind {
    /// Stable wire value used in API payloads and fixtures.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Login => "login",
            Self::FreeAi => "free-ai",
        }
    }

    /// Parses the wire value, refusing unknown purposes.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "login" => Some(Self::Login),
            "free-ai" | "free_ai" | "freeai" => Some(Self::FreeAi),
            _ => None,
        }
    }
}

/// Active pairing code returned to the signed-in page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairingCode {
    pub code: String,
    pub kind: PairingKind,
    pub expires_at: i64,
}

impl PairingCode {
    /// Whole seconds left before the code expires, never negative.
    pub fn expires_in(&self, now: i64) -> i64 {
        (self.expires_at - now).max(0)
    }
}

/// Identity authorized by a redeemed pairing code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClaimedPairing {
    pub user_id: Uuid,
    pub kind: PairingKind,
}

/// Why a code could not be claimed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairingError {
    Invalid,
    Expired,
    Unavailable,
}

impl PairingError {
    /// Stable machine-readable error code for HTTP/UI mapping.
    pub const fn code(self) -> &'static str {
        match self {
            Self::Invalid => "pairing-invalid-code",
            Self::Expired => "pairing-code-expired",
            Self::Unavailable => "pairing-unavailable",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    user_id: Uuid,
    kind: PairingKind,
    expires_at: i64,
}

/// In-memory pairing store. Every method takes `now` so tests and fixtures do
/// not depend on wall-clock time; `seed` is idempotent.
#[derive(Debug, Default)]
pub struct PairingStore {
    entries: HashMap<String, Entry>,
}

/// Strips separators and normalizes to uppercase ASCII alphanumerics.
pub fn normalize_code(value: &str) -> String {
    value
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .map(|character| character.to_ascii_uppercase())
        .collect()
}

/// Formats a normalized code in readable four-character groups.
pub fn format_code(normalized: &str) -> String {
    if normalized.is_empty() {
        return String::new();
    }
    let mut parts = Vec::new();
    for chunk in normalized.as_bytes().chunks(4) {
        parts.push(String::from_utf8_lossy(chunk).into_owned());
    }
    parts.join("-")
}

fn generated_code() -> String {
    let raw = Uuid::new_v4().simple().to_string().to_ascii_uppercase();
    let short: String = raw.chars().take(12).collect();
    format_code(&short)
}

impl PairingStore {
    fn prune(&mut self, now: i64) {
        self.entries.retain(|_, entry| entry.expires_at > now);
    }

    /// Creates a single active code for `(user_id, kind)`, replacing any older
    /// code the person had for that purpose.
    pub fn create(&mut self, user_id: Uuid, kind: PairingKind, now: i64) -> PairingCode {
        self.prune(now);
        self.entries
            .retain(|_, entry| !(entry.user_id == user_id && entry.kind == kind));
        let mut normalized = normalize_code(&generated_code());
        while normalized.len() < 12 || self.entries.contains_key(&normalized) {
            normalized = normalize_code(&generated_code());
        }
        let expires_at = now.saturating_add(CODE_TTL_SECS);
        self.entries.insert(
            normalized.clone(),
            Entry {
                user_id,
                kind,
                expires_at,
            },
        );
        PairingCode {
            code: format_code(&normalized),
            kind,
            expires_at,
        }
    }

    /// Inserts a deterministic code. Repeating the same call leaves the store
    /// in the same state, so fixture seeding is idempotent.
    pub fn seed(
        &mut self,
        user_id: Uuid,
        kind: PairingKind,
        code: &str,
        expires_at: i64,
    ) -> Option<PairingCode> {
        let normalized = normalize_code(code);
        if normalized.is_empty() {
            return None;
        }
        self.entries
            .retain(|_, entry| !(entry.user_id == user_id && entry.kind == kind));
        self.entries.insert(
            normalized.clone(),
            Entry {
                user_id,
                kind,
                expires_at,
            },
        );
        Some(PairingCode {
            code: format_code(&normalized),
            kind,
            expires_at,
        })
    }

    /// Returns the active code for `(user_id, kind)`, pruning expired codes.
    pub fn active(&mut self, user_id: Uuid, kind: PairingKind, now: i64) -> Option<PairingCode> {
        self.prune(now);
        self.entries.iter().find_map(|(code, entry)| {
            (entry.user_id == user_id && entry.kind == kind).then(|| PairingCode {
                code: format_code(code),
                kind: entry.kind,
                expires_at: entry.expires_at,
            })
        })
    }

    /// Redeems a code only for the expected purpose. A code for another purpose
    /// is rejected without being consumed.
    pub fn claim(
        &mut self,
        code: &str,
        expected_kind: PairingKind,
        now: i64,
    ) -> Result<ClaimedPairing, PairingError> {
        let normalized = normalize_code(code);
        if normalized.is_empty() {
            return Err(PairingError::Invalid);
        }
        let Some(entry) = self.entries.get(&normalized) else {
            return Err(PairingError::Invalid);
        };
        if entry.kind != expected_kind {
            return Err(PairingError::Invalid);
        }
        let entry = match self.entries.remove(&normalized) {
            Some(entry) => entry,
            None => return Err(PairingError::Invalid),
        };
        if entry.expires_at <= now {
            return Err(PairingError::Expired);
        }
        Ok(ClaimedPairing {
            user_id: entry.user_id,
            kind: entry.kind,
        })
    }

    /// Removes the active code for one purpose without touching the other.
    pub fn clear(&mut self, user_id: Uuid, kind: PairingKind) {
        self.entries
            .retain(|_, entry| !(entry.user_id == user_id && entry.kind == kind));
    }

    /// Removes every pairing code for the person.
    pub fn clear_all(&mut self, user_id: Uuid) {
        self.entries.retain(|_, entry| entry.user_id != user_id);
    }

    /// Number of stored entries (active or not yet pruned). Used by fixtures.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the store has no entries.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Clears the whole store for tests and deterministic fixture resets.
    pub fn reset(&mut self) {
        self.entries.clear();
    }
}

static STORE: LazyLock<Mutex<PairingStore>> = LazyLock::new(|| Mutex::new(PairingStore::default()));

/// Creates a code in the process-wide store using the current clock.
pub fn create_pairing_code(
    user_id: Uuid,
    kind: PairingKind,
) -> Result<PairingCode, PairingError> {
    let mut store = STORE.lock().map_err(|_| PairingError::Unavailable)?;
    Ok(store.create(user_id, kind, now()))
}

/// Returns the active code in the process-wide store.
pub fn active_pairing_code(user_id: Uuid, kind: PairingKind) -> Option<PairingCode> {
    let mut store = STORE.lock().ok()?;
    store.active(user_id, kind, now())
}

/// Redeems a code from the process-wide store.
pub fn claim_pairing_code(
    code: &str,
    expected_kind: PairingKind,
) -> Result<ClaimedPairing, PairingError> {
    let mut store = STORE.lock().map_err(|_| PairingError::Unavailable)?;
    store.claim(code, expected_kind, now())
}

/// Clears one purpose for a person in the process-wide store.
pub fn clear_pairing_for_user(user_id: Uuid, kind: PairingKind) {
    if let Ok(mut store) = STORE.lock() {
        store.clear(user_id, kind);
    }
}

/// Clears every purpose for a person in the process-wide store.
pub fn clear_all_pairings_for_user(user_id: Uuid) {
    if let Ok(mut store) = STORE.lock() {
        store.clear_all(user_id);
    }
}

/// Seeds the committed deterministic fixture into the process-wide store.
pub fn seed_fixture() -> Result<fixture::FixtureSeedReport, String> {
    let parsed = fixture::load_fixture()?;
    let mut store = STORE
        .lock()
        .map_err(|_| "pairing store unavailable".to_string())?;
    fixture::seed_fixture_in(&mut store, &parsed)
}

#[cfg(test)]
mod tests;
