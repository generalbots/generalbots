//! Shared session, revocation, CSRF and atomic rate-limit adapter (#4560).
//!
//! The same API maps to the existing Redis-backed stores when distributed and
//! to this synchronized local store in `--role all`. An unavailable shared
//! dependency reports the safe unavailable state instead of accepting from a
//! process-local fallback.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use botcontracts::auth::{
    availability_action, AuthAction, AuthAvailability, CsrfRecord, RateLimitDecision,
    RateLimitRequest, RevocationEntry, SharedSession,
};

use crate::lock;

#[derive(Default)]
struct State {
    sessions: HashMap<String, SharedSession>,
    revocations: HashMap<String, RevocationEntry>,
    csrf: HashMap<String, CsrfRecord>,
    rate_windows: HashMap<(String, String, String, i64), u32>,
    accepted_key_versions: HashSet<u32>,
    required_key_version: u32,
}

pub struct SharedAuthCoordinator {
    state: Mutex<State>,
}

impl SharedAuthCoordinator {
    #[must_use]
    pub fn new(initial_key_version: u32) -> Self {
        let mut accepted = HashSet::new();
        accepted.insert(initial_key_version);
        Self {
            state: Mutex::new(State {
                accepted_key_versions: accepted,
                required_key_version: initial_key_version,
                ..State::default()
            }),
        }
    }

    pub fn create_session(
        &self,
        session_id: &str,
        user_id: &str,
        tenant_id: &str,
        roles: Vec<String>,
        now_ms: i64,
        ttl_ms: i64,
    ) -> Result<SharedSession, String> {
        if session_id.trim().is_empty()
            || user_id.trim().is_empty()
            || tenant_id.trim().is_empty()
            || ttl_ms <= 0
        {
            return Err("session id, user, tenant and positive ttl are required".to_string());
        }
        if roles.is_empty() {
            return Err("session must carry at least one role".to_string());
        }
        let mut state = lock(&self.state);
        let session = SharedSession {
            session_id: session_id.to_string(),
            user_id: user_id.to_string(),
            tenant_id: tenant_id.to_string(),
            roles,
            issued_at_ms: now_ms,
            expires_at_ms: now_ms.saturating_add(ttl_ms),
            key_version: state.required_key_version,
            email: String::new(),
            username: String::new(),
        };
        state.sessions.insert(session_id.to_string(), session.clone());
        Ok(session)
    }

    /// Validate a session from any replica. Expiry, key version and revocation
    /// are all checked against the shared authority.
    pub fn validate_session(
        &self,
        session_id: &str,
        tenant_id: &str,
        now_ms: i64,
    ) -> Result<SharedSession, String> {
        let state = lock(&self.state);
        if state.revocations.contains_key(session_id) {
            return Err("session revoked".to_string());
        }
        let Some(session) = state.sessions.get(session_id) else {
            return Err("unknown session".to_string());
        };
        if session.tenant_id.as_str() != tenant_id {
            return Err("session tenant mismatch".to_string());
        }
        if session.is_expired(now_ms) {
            return Err("session expired".to_string());
        }
        if !state.accepted_key_versions.contains(&session.key_version) {
            return Err("session key version no longer accepted".to_string());
        }
        Ok(session.clone())
    }

    pub fn revoke_session(&self, session_id: &str, tenant_id: &str, now_ms: i64) {
        let mut state = lock(&self.state);
        let expires_at_ms = state
            .sessions
            .get(session_id)
            .map(|session| session.expires_at_ms)
            .unwrap_or(now_ms);
        state.revocations.insert(
            session_id.to_string(),
            RevocationEntry {
                token_id: session_id.to_string(),
                tenant_id: tenant_id.to_string(),
                expires_at_ms,
                revoked_at_ms: now_ms,
            },
        );
        state.sessions.remove(session_id);
        state.csrf.retain(|_, record| record.session_id.as_str() != session_id);
    }

    pub fn issue_csrf(
        &self,
        session_id: &str,
        token_hash: &str,
        now_ms: i64,
        ttl_ms: i64,
    ) -> Result<CsrfRecord, String> {
        if token_hash.trim().is_empty() {
            return Err("csrf token hash is required".to_string());
        }
        let mut state = lock(&self.state);
        let session = state
            .sessions
            .get(session_id)
            .cloned()
            .ok_or_else(|| "cannot issue csrf for unknown session".to_string())?;
        if session.is_expired(now_ms) || state.revocations.contains_key(session_id) {
            return Err("session is not active".to_string());
        }
        let key_version = state.required_key_version;
        let record = CsrfRecord {
            token_hash: token_hash.to_string(),
            session_id: session_id.to_string(),
            tenant_id: session.tenant_id,
            expires_at_ms: now_ms.saturating_add(ttl_ms.max(1)),
            key_version,
        };
        state.csrf.insert(session_id.to_string(), record.clone());
        Ok(record)
    }

    pub fn verify_csrf(&self, session_id: &str, token_hash: &str, now_ms: i64) -> bool {
        let state = lock(&self.state);
        if state.revocations.contains_key(session_id) {
            return false;
        }
        let Some(record) = state.csrf.get(session_id) else {
            return false;
        };
        record.token_hash.as_str() == token_hash
            && now_ms < record.expires_at_ms
            && state.accepted_key_versions.contains(&record.key_version)
            && state
                .sessions
                .get(session_id)
                .is_some_and(|session| !session.is_expired(now_ms))
    }

    /// Atomic fixed-window limit keyed by tenant, identity, route and window.
    /// Identical local identifiers in different tenants never collide.
    pub fn check_rate_limit(&self, request: &RateLimitRequest) -> Result<RateLimitDecision, String> {
        if !request.valid() {
            return Err("invalid rate limit request".to_string());
        }
        let window_start = request.window_start_ms();
        let window_ms = (request.window_seconds.max(1) as i64) * 1000;
        let key = (
            request.tenant_id.clone(),
            request.identity.clone(),
            request.route.clone(),
            window_start,
        );
        let mut state = lock(&self.state);
        let current = *state.rate_windows.get(&key).unwrap_or(&0);
        let reset_at_ms = window_start.saturating_add(window_ms);
        if current >= request.limit {
            return Ok(RateLimitDecision {
                allowed: false,
                remaining: 0,
                reset_at_ms,
                retry_after_seconds: ((reset_at_ms - request.now_ms).max(1) as u64 + 999) / 1000,
            });
        }
        let next = current + 1;
        state.rate_windows.insert(key, next);
        Ok(RateLimitDecision {
            allowed: true,
            remaining: request.limit - next,
            reset_at_ms,
            retry_after_seconds: 0,
        })
    }

    /// Planned key rotation keeps the previous version accepted during the
    /// rolling upgrade window until explicitly retired.
    pub fn rotate_key(&self, new_version: u32) {
        let mut state = lock(&self.state);
        state.required_key_version = new_version;
        state.accepted_key_versions.insert(new_version);
    }

    pub fn retire_key_version(&self, version: u32) -> bool {
        let mut state = lock(&self.state);
        if version == state.required_key_version {
            return false;
        }
        state.accepted_key_versions.remove(&version)
    }

    pub fn key_version_matches(&self, version: u32) -> bool {
        lock(&self.state).required_key_version == version
    }

    #[must_use]
    pub fn availability(&self, required_services_up: bool, observed_key_version: u32) -> AuthAvailability {
        if !required_services_up {
            return AuthAvailability::Unavailable {
                reason: "shared auth dependency unavailable".to_string(),
            };
        }
        if !self.key_version_matches(observed_key_version) {
            return AuthAvailability::Unavailable {
                reason: "signing key version mismatch".to_string(),
            };
        }
        AuthAvailability::Ready
    }

    pub fn authorize_request(
        &self,
        session_id: &str,
        tenant_id: &str,
        now_ms: i64,
        services_up: bool,
        observed_key_version: u32,
    ) -> AuthAction {
        let availability = self.availability(services_up, observed_key_version);
        let valid = self.validate_session(session_id, tenant_id, now_ms).is_ok();
        availability_action(&availability, valid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn rate(tenant: &str, identity: &str, now_ms: i64) -> RateLimitRequest {
        RateLimitRequest {
            tenant_id: tenant.to_string(),
            identity: identity.to_string(),
            route: "/api/chat".to_string(),
            window_seconds: 60,
            limit: 2,
            now_ms,
        }
    }

    #[test]
    fn login_on_a_works_on_b_and_logout_on_a_blocks_b() {
        let auth = SharedAuthCoordinator::new(1);
        auth.create_session("s1", "u1", "t1", vec!["admin".into()], 100, 1_000)
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(auth.validate_session("s1", "t1", 200).is_ok());
        auth.revoke_session("s1", "t1", 250);
        assert!(auth.validate_session("s1", "t1", 260).is_err());
        assert!(!auth.verify_csrf("s1", "hash", 260));
    }

    #[test]
    fn csrf_and_key_rotation_behave_safely() {
        let auth = SharedAuthCoordinator::new(1);
        auth.create_session("s1", "u1", "t1", vec!["user".into()], 100, 1_000)
            .unwrap_or_else(|e| panic!("{e}"));
        auth.issue_csrf("s1", "abc", 100, 500)
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(auth.verify_csrf("s1", "abc", 200));
        assert!(!auth.verify_csrf("s1", "wrong", 200));
        auth.rotate_key(2);
        assert!(auth.validate_session("s1", "t1", 300).is_ok());
        assert_eq!(
            auth.availability(true, 1),
            AuthAvailability::Unavailable {
                reason: "signing key version mismatch".to_string()
            }
        );
        auth.retire_key_version(1);
        assert!(auth.validate_session("s1", "t1", 400).is_err());
    }

    #[test]
    fn concurrent_traffic_shares_one_limit_and_tenants_do_not_collide() {
        let auth = Arc::new(SharedAuthCoordinator::new(1));
        let first = auth.check_rate_limit(&rate("t1", "u1", 1_000));
        let second = auth.check_rate_limit(&rate("t1", "u1", 1_001));
        let blocked = auth.check_rate_limit(&rate("t1", "u1", 1_002));
        assert!(first.map(|d| d.allowed).unwrap_or(false));
        assert!(second.map(|d| d.allowed).unwrap_or(false));
        assert!(!blocked.map(|d| d.allowed).unwrap_or(true));
        assert!(auth
            .check_rate_limit(&rate("t2", "u1", 1_003))
            .map(|d| d.allowed)
            .unwrap_or(false));

        let handles: Vec<_> = (0..8)
            .map(|_| {
                let auth = auth.clone();
                std::thread::spawn(move || {
                    auth.check_rate_limit(&rate("t3", "shared", 2_000))
                        .map(|d| d.allowed)
                        .unwrap_or(false)
                })
            })
            .collect();
        let allowed = handles
            .into_iter()
            .filter_map(|handle| handle.join().ok())
            .filter(|allowed| *allowed)
            .count();
        assert_eq!(allowed, 2);
    }
}
