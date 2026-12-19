//! Shared authentication coordination contracts (#4560).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedSession {
    pub session_id: String,
    pub user_id: String,
    pub tenant_id: String,
    pub roles: Vec<String>,
    pub issued_at_ms: i64,
    pub expires_at_ms: i64,
    pub key_version: u32,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub username: String,
}

impl SharedSession {
    #[must_use]
    pub fn is_expired(&self, now_ms: i64) -> bool {
        now_ms >= self.expires_at_ms
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CsrfRecord {
    pub token_hash: String,
    pub session_id: String,
    pub tenant_id: String,
    pub expires_at_ms: i64,
    pub key_version: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevocationEntry {
    pub token_id: String,
    pub tenant_id: String,
    pub expires_at_ms: i64,
    pub revoked_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RateLimitRequest {
    pub tenant_id: String,
    pub identity: String,
    pub route: String,
    pub window_seconds: u64,
    pub limit: u32,
    pub now_ms: i64,
}

impl RateLimitRequest {
    #[must_use]
    pub fn window_start_ms(&self) -> i64 {
        let window_ms = (self.window_seconds.max(1) as i64) * 1000;
        (self.now_ms / window_ms) * window_ms
    }

    #[must_use]
    pub fn valid(&self) -> bool {
        !self.tenant_id.trim().is_empty()
            && !self.identity.trim().is_empty()
            && !self.route.trim().is_empty()
            && self.limit > 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RateLimitDecision {
    pub allowed: bool,
    pub remaining: u32,
    pub reset_at_ms: i64,
    pub retry_after_seconds: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuthAvailability {
    Ready,
    Degraded { reason: String },
    Unavailable { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuthAction {
    Allow,
    Unavailable,
    Reject(String),
}

/// Resolve a distributed auth check into the safe response shape. A required
/// shared dependency that is down must never fall back to a process-local
/// cache or accept an unverifiable identity.
#[must_use]
pub fn availability_action(availability: &AuthAvailability, token_valid: bool) -> AuthAction {
    match availability {
        AuthAvailability::Unavailable { reason: _ } => AuthAction::Unavailable,
        AuthAvailability::Degraded { .. } => {
            if token_valid {
                AuthAction::Allow
            } else {
                AuthAction::Unavailable
            }
        }
        AuthAvailability::Ready => {
            if token_valid {
                AuthAction::Allow
            } else {
                AuthAction::Reject("invalid or revoked session".to_string())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_are_stable_for_a_tenant_window() {
        let req = RateLimitRequest {
            tenant_id: "t".to_string(),
            identity: "u".to_string(),
            route: "/api/chat".to_string(),
            window_seconds: 60,
            limit: 10,
            now_ms: 1_700_000_045_000,
        };
        assert_eq!(req.window_start_ms() % 60_000, 0);
        assert!(req.window_start_ms() <= req.now_ms);
    }

    #[test]
    fn unavailable_auth_never_falls_back_to_local_accept() {
        let down = AuthAvailability::Unavailable {
            reason: "redis down".to_string(),
        };
        assert_eq!(availability_action(&down, true), AuthAction::Unavailable);
        let ready = AuthAvailability::Ready;
        assert_eq!(
            availability_action(&ready, false),
            AuthAction::Reject("invalid or revoked session".to_string())
        );
    }
}
