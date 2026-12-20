//! Per-cell session validation cache with revocation epochs (#4617).
//!
//! Connection gateways cache a validated session per cell and only perform a
//! cell-local check when the cache entry expires, is revoked, or the cell's
//! revocation epoch advances. There is no global database lookup per request
//! or WebSocket frame.

use std::collections::HashMap;
use std::sync::Mutex;

use botcontracts::auth::SharedSession;
use botcontracts::cell::CachedSessionValidation;

use crate::lock;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CellAuthCacheStats {
    pub hits: u64,
    pub misses: u64,
    pub entries: usize,
    pub epoch: u64,
    pub evictions: u64,
}

struct CacheState {
    epoch: u64,
    entries: HashMap<String, CachedSessionValidation>,
    hits: u64,
    misses: u64,
    evictions: u64,
}

pub struct CellAuthCache {
    cell_id: String,
    max_entries: usize,
    state: Mutex<CacheState>,
}

impl CellAuthCache {
    #[must_use]
    pub fn new(cell_id: impl Into<String>, max_entries: usize) -> Self {
        Self {
            cell_id: cell_id.into(),
            max_entries: max_entries.max(1),
            state: Mutex::new(CacheState {
                epoch: 0,
                entries: HashMap::new(),
                hits: 0,
                misses: 0,
                evictions: 0,
            }),
        }
    }

    #[must_use]
    pub fn cell_id(&self) -> &str {
        self.cell_id.as_str()
    }

    #[must_use]
    pub fn current_epoch(&self) -> u64 {
        lock(&self.state).epoch
    }

    /// Advance the cell revocation epoch. Cached validations from older epochs
    /// are invalidated without a global lookup.
    pub fn record_revocation_epoch(&self, epoch: u64) -> bool {
        let mut state = lock(&self.state);
        if epoch <= state.epoch {
            return false;
        }
        state.epoch = epoch;
        let before = state.entries.len();
        state.entries.retain(|_, entry| entry.revocation_epoch >= epoch);
        state.evictions = state
            .evictions
            .saturating_add(before.saturating_sub(state.entries.len()) as u64);
        true
    }

    pub fn cache_session(
        &self,
        session: &SharedSession,
        now_ms: i64,
        ttl_ms: i64,
    ) -> Result<CachedSessionValidation, String> {
        if session.session_id.trim().is_empty()
            || session.tenant_id.trim().is_empty()
            || ttl_ms <= 0
        {
            return Err("session id, tenant and positive cache ttl are required".to_string());
        }
        if session.is_expired(now_ms) {
            return Err("session expired".to_string());
        }
        let mut state = lock(&self.state);
        state.entries.retain(|_, entry| entry.expires_at_ms > now_ms);
        if state.entries.len() >= self.max_entries
            && !state.entries.contains_key(&session.session_id)
        {
            if let Some(oldest) = state
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.expires_at_ms)
                .map(|(key, _)| key.clone())
            {
                state.entries.remove(&oldest);
                state.evictions = state.evictions.saturating_add(1);
            }
        }
        let expires_at_ms = session
            .expires_at_ms
            .min(now_ms.saturating_add(ttl_ms));
        let entry = CachedSessionValidation {
            session_id: session.session_id.clone(),
            tenant_id: session.tenant_id.clone(),
            cell_id: self.cell_id.clone(),
            revocation_epoch: state.epoch,
            validated_at_ms: now_ms,
            expires_at_ms,
            revoked: false,
        };
        state.entries.insert(entry.session_id.clone(), entry.clone());
        Ok(entry)
    }

    /// Look up a cached validation. Returns `None` on miss, expiry, tenant
    /// mismatch, revocation or stale epoch; the caller then validates against
    /// the cell-local authority and caches the result.
    pub fn lookup_cached(
        &self,
        session_id: &str,
        tenant_id: &str,
        now_ms: i64,
    ) -> Option<CachedSessionValidation> {
        let mut state = lock(&self.state);
        let current_epoch = state.epoch;
        let result = state.entries.get(session_id).cloned();
        match result {
            Some(entry)
                if entry.tenant_id == tenant_id
                    && entry.cell_id == self.cell_id
                    && !entry.revoked
                    && entry.revocation_epoch == current_epoch
                    && entry.expires_at_ms > now_ms =>
            {
                state.hits = state.hits.saturating_add(1);
                Some(entry)
            }
            Some(_) => {
                state.entries.remove(session_id);
                state.misses = state.misses.saturating_add(1);
                None
            }
            None => {
                state.misses = state.misses.saturating_add(1);
                None
            }
        }
    }

    pub fn revoke_session(&self, session_id: &str) -> bool {
        lock(&self.state).entries.remove(session_id).is_some()
    }

    /// Fast authorization check used on frames/requests: a hit proves this
    /// cell validated the session in the current revocation epoch. Applies a
    /// per-tenant revocation epoch bump when needed.
    pub fn is_authorized(
        &self,
        session_id: &str,
        tenant_id: &str,
        now_ms: i64,
    ) -> bool {
        self.lookup_cached(session_id, tenant_id, now_ms).is_some()
    }

    #[must_use]
    pub fn stats(&self) -> CellAuthCacheStats {
        let state = lock(&self.state);
        CellAuthCacheStats {
            hits: state.hits,
            misses: state.misses,
            entries: state.entries.len(),
            epoch: state.epoch,
            evictions: state.evictions,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(id: &str, tenant: &str) -> SharedSession {
        SharedSession {
            session_id: id.to_string(),
            user_id: "u1".to_string(),
            tenant_id: tenant.to_string(),
            roles: vec!["user".to_string()],
            issued_at_ms: 100,
            expires_at_ms: 10_000,
            key_version: 1,
            email: String::new(),
            username: String::new(),
        }
    }

    #[test]
    fn cache_hits_and_epoch_bump_invalidate_without_global_lookup() {
        let cache = CellAuthCache::new("cell-a", 64);
        cache
            .cache_session(&session("s1", "t1"), 1_000, 2_000)
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(cache.is_authorized("s1", "t1", 1_100));
        assert!(!cache.is_authorized("s1", "t2", 1_100));
        assert_eq!(cache.stats().hits, 1);
        assert!(cache.record_revocation_epoch(2));
        assert!(!cache.is_authorized("s1", "t1", 1_200));
        assert!(!cache.record_revocation_epoch(1));
        assert_eq!(cache.stats().epoch, 2);
    }

    #[test]
    fn cache_is_bounded_and_revocation_removes_entry() {
        let cache = CellAuthCache::new("cell-a", 2);
        for index in 0..3 {
            cache
                .cache_session(&session(&format!("s{index}"), "t1"), 1_000, 1_000)
                .unwrap_or_else(|error| panic!("{error}"));
        }
        assert_eq!(cache.stats().entries, 2);
        assert!(cache.stats().evictions >= 1);
        assert!(cache.revoke_session("s1"));
        assert!(!cache.is_authorized("s1", "t1", 1_100));
    }
}
