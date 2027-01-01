//! Short-lived device pairing primitives (#4638).
//!
//! * `Login` authorizes another browser/device to sign in.
//! * `FreeAi` pairs the browser extension with the Free AI relay.
//!
//! Production requests, paired-device grants and scoped tokens are persisted in
//! PostgreSQL by the server (`auth_device_pairings` / `auth_device_grants`).
//! Only SHA-256 digests of pairing codes and bearer tokens are stored. The
//! in-memory [`PairingStore`] below exists only for deterministic fixture
//! tests; HTTP handlers use the durable PostgreSQL store.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub mod fixture;
mod grants;
pub mod postgres;
mod requests;

pub use postgres::{
    active_pairing, active_request, approve_request, cancel_pairings, cancel_request, claim_pairing,
    claim_request, cleanup_expired, create_pairing, create_request, deny_pairing, deny_request,
    grant_is_revoked, hash_code, hash_pairing_code, hash_secret, hash_token, issue_login_token,
    issue_relay_tokens, issue_token, latest_request, list_grants, record_grant, refresh_relay_tokens,
    revoke_grant, revoke_grants, touch_grant, validate_relay_token, ActivePairing, DeviceGrant,
    IssuedPairing, IssuedToken, PairingRequestRow, RelayTokens, ValidatedToken,
};

/// Pairing codes live for ten minutes.
pub const CODE_TTL_SECS: i64 = 10 * 60;

/// Free AI relay access token lifetime (one hour, refreshed separately).
pub const RELAY_TOKEN_TTL_SECS: i64 = 60 * 60;

/// Free AI relay refresh token lifetime (30 days, rotated on use).
pub const RELAY_REFRESH_TTL_SECS: i64 = 30 * 24 * 60 * 60;

/// Login device-scoped suite token lifetime.
pub const LOGIN_DEVICE_TOKEN_TTL_SECS: i64 = 24 * 60 * 60;

/// Scope stored on device-bound login tokens.
pub const SCOPE_LOGIN: &str = "login";
/// Scope stored on Free AI relay access tokens.
pub const SCOPE_RELAY: &str = "free-ai-relay";
/// Scope stored on Free AI relay refresh tokens.
pub const SCOPE_RELAY_REFRESH: &str = "free-ai-refresh";

/// Prefix of device-scoped login suite tokens.
pub const LOGIN_TOKEN_PREFIX: &str = "gb_dev_";
/// Prefix of Free AI relay access tokens.
pub const RELAY_TOKEN_PREFIX: &str = "gb_relay_";
/// Prefix of Free AI relay refresh tokens.
pub const RELAY_REFRESH_PREFIX: &str = "gb_relay_refresh_";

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

/// Identity authorized by a redeemed pairing code (fixture store).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClaimedPairing {
    pub user_id: Uuid,
    pub kind: PairingKind,
}

/// Explicit lifecycle state of a durable device request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PairingState {
    Pending,
    Approved,
    Denied,
    Cancelled,
    Claimed,
    Expired,
}

impl PairingState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Approved => "approved",
            Self::Denied => "denied",
            Self::Cancelled => "cancelled",
            Self::Claimed => "claimed",
            Self::Expired => "expired",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "pending" => Some(Self::Pending),
            "approved" => Some(Self::Approved),
            "denied" => Some(Self::Denied),
            "cancelled" => Some(Self::Cancelled),
            "claimed" | "consumed" => Some(Self::Claimed),
            "expired" => Some(Self::Expired),
            _ => None,
        }
    }

    pub const fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Denied | Self::Cancelled | Self::Claimed | Self::Expired
        )
    }

    pub const fn is_claimable(self) -> bool {
        matches!(self, Self::Approved)
    }
}

/// Device metadata captured when a request is created, approved or claimed.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DeviceMetadata {
    pub device_name: String,
    pub platform: String,
    pub user_agent: String,
    pub ip_address: String,
}

impl DeviceMetadata {
    /// Builds bounded metadata from optional client-supplied labels and headers.
    pub fn new(
        device_name: Option<&str>,
        platform: Option<&str>,
        user_agent: Option<&str>,
        ip_address: Option<&str>,
    ) -> Self {
        Self {
            device_name: bounded_text(device_name, 120),
            platform: bounded_text(platform, 120),
            user_agent: bounded_text(user_agent, 512),
            ip_address: bounded_text(ip_address, 64),
        }
    }
}

/// Trims and bounds arbitrary metadata to printable characters.
pub fn bounded_text(value: Option<&str>, max_chars: usize) -> String {
    let Some(raw) = value else {
        return String::new();
    };
    raw.chars()
        .filter(|character| !character.is_control())
        .take(max_chars)
        .collect::<String>()
        .trim()
        .to_string()
}

/// Why a code could not be claimed or transitioned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairingError {
    Invalid,
    Expired,
    Unavailable,
    Denied,
    Cancelled,
    NotApproved,
    AlreadyUsed,
    InvalidTransition,
    CrossOrigin,
}

impl From<diesel::result::Error> for PairingError {
    fn from(_error: diesel::result::Error) -> Self {
        Self::Unavailable
    }
}

impl PairingError {
    /// Stable machine-readable error code for HTTP/UI mapping.
    pub const fn code(self) -> &'static str {
        match self {
            Self::Invalid => "pairing-invalid-code",
            Self::Expired => "pairing-code-expired",
            Self::Unavailable => "pairing-unavailable",
            Self::Denied => "pairing-request-denied",
            Self::Cancelled => "pairing-request-cancelled",
            Self::NotApproved => "pairing-not-approved",
            Self::AlreadyUsed => "pairing-code-used",
            Self::InvalidTransition => "pairing-invalid-state",
            Self::CrossOrigin => "pairing-cross-origin",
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

/// SHA-256 hex digest used for pairing codes and bearer tokens at rest.
pub fn hash_secret(value: &str) -> String {
    format!("{:x}", Sha256::digest(value.as_bytes()))
}

/// Hashes a normalized pairing code for lookup/storage.
pub fn hash_code(value: &str) -> String {
    hash_secret(&normalize_code(value))
}

/// Validates the canonical 12-character pairing code shape.
pub fn is_valid_code_shape(value: &str) -> bool {
    let normalized = normalize_code(value);
    normalized.len() == 12 && normalized.chars().all(|character| character.is_ascii_alphanumeric())
}

/// Generates a fresh formatted pairing code (12 unambiguous alphanumerics).
pub fn generated_code() -> String {
    let raw = Uuid::new_v4().simple().to_string().to_ascii_uppercase();
    let short: String = raw.chars().take(12).collect();
    format_code(&short)
}

/// Generates a scoped bearer token with the prefix for its scope.
pub fn generate_scoped_token(scope: &str) -> String {
    let prefix = match scope {
        SCOPE_LOGIN => LOGIN_TOKEN_PREFIX,
        SCOPE_RELAY => RELAY_TOKEN_PREFIX,
        SCOPE_RELAY_REFRESH => RELAY_REFRESH_PREFIX,
        _ => "gb_token_",
    };
    format!("{prefix}{}_{}", Uuid::new_v4(), now())
}

/// True when the token carries the device-scoped login prefix.
pub fn is_login_device_token(token: &str) -> bool {
    token.starts_with(LOGIN_TOKEN_PREFIX)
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

/// Seeds the committed deterministic fixture into a caller-owned fixture store.
pub fn seed_fixture() -> Result<fixture::FixtureSeedReport, String> {
    let parsed = fixture::load_fixture()?;
    let mut store = PairingStore::default();
    fixture::seed_fixture_in(&mut store, &parsed)
}

#[cfg(test)]
mod tests;
