//! The deployment-wide connection ledger (#3281).
//!
//! A lease is reserved *before* a pool is opened and released exactly once,
//! when the pool that owns the [`ConnectionPermit`] is dropped. A refusal
//! leaves the ledger untouched, so an exhausted deployment never drifts
//! upwards: the counter is the number of connections the process really
//! holds, not the number of requests it served.

use super::error::{BudgetRefusal, ConnectionBudgetError};
use super::policy::ConnectionPolicy;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// A stable, tenant-scoped key for a connection lease.
///
/// Keys are deliberately coarse (`bot:<uuid>`, `db:<name>`, `reader:<name>`)
/// and are never rendered into an API body: observability exposes counts, not
/// identifiers. The reader key is derived from the database *name* only, so
/// no credential, host or DSN ever becomes a key.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PoolKey(String);

impl PoolKey {
    pub fn new(label: impl Into<String>) -> Self {
        Self(label.into())
    }

    /// Lease for one bot database pool.
    pub fn bot(bot_id: uuid::Uuid) -> Self {
        Self(format!("bot:{bot_id}"))
    }

    /// Lease for an on-demand project/dev database pool.
    pub fn database(name: &str) -> Self {
        Self(format!("db:{name}"))
    }

    /// Lease for the idle read-only clients of one tenant database.
    pub fn reader(name: &str) -> Self {
        Self(format!("reader:{name}"))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Extracts the database name from a connection URL so it can be used as a
/// lease key. Returns `None` when the trailing segment is not a plain
/// PostgreSQL identifier, which keeps credentials and query strings out of
/// keys (the URL itself is never stored or logged).
pub fn database_name_from_url(url: &str) -> Option<String> {
    let without_query = match url.split_once('?') {
        Some((head, _)) => head,
        None => url,
    };
    let name = without_query.rsplit('/').next()?;
    if name.is_empty() || name.len() > 63 {
        return None;
    }
    let valid = name
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if valid {
        Some(name.to_string())
    } else {
        None
    }
}

#[derive(Debug, Default)]
struct LedgerState {
    leases: HashMap<PoolKey, usize>,
    reserved: usize,
    acquisitions: u64,
    refusals: u64,
    evictions: u64,
    peak: usize,
    admission_waits: u64,
    admission_wait_us: u64,
    checkout_failures: u64,
    /// Bounded ring of the most recent refusals, so the HTTP layer can turn
    /// "the trait returned `None`" back into the typed refusal that caused it.
    refusals_by_key: VecDeque<(PoolKey, ConnectionBudgetError, Instant)>,
}

/// A different refusal per key is all the HTTP layer needs; the ring is
/// bounded so an attacker cannot grow it by opening tenants.
const MAX_TRACKED_REFUSALS: usize = 64;

/// How long a recorded refusal may be consumed. A failure that comes from a
/// different cause (a bot that is simply inactive) must not be reported as a
/// budget refusal just because that tenant overflowed minutes ago.
const REFUSAL_TTL: Duration = Duration::from_secs(5);

/// Observable counters. No tenant identifier, database name or DSN appears.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ConnectionBudgetSnapshot {
    pub total_connections: usize,
    pub reserved_connections: usize,
    pub main_pool_connections: usize,
    pub tenant_capacity: usize,
    pub tenant_pool_connections: usize,
    pub reader_stash_connections: usize,
    pub tenant_connections: usize,
    pub tenant_pools: usize,
    pub max_tenant_pools: usize,
    pub peak_tenant_connections: usize,
    pub acquisitions: u64,
    pub refusals: u64,
    pub evictions: u64,
    /// Admissions that had to evict an idle pool first.
    pub admission_waits: u64,
    /// Total time spent evicting before an admission, in microseconds.
    pub admission_wait_us: u64,
    /// Checkouts that failed (usually an r2d2 acquisition timeout).
    pub checkout_failures: u64,
    pub last_refusal_reason: Option<String>,
}

/// Deployment-wide connection ledger.
#[derive(Debug)]
pub struct ConnectionBudget {
    policy: ConnectionPolicy,
    state: Mutex<LedgerState>,
}

impl ConnectionBudget {
    pub fn new(policy: ConnectionPolicy) -> Self {
        Self {
            policy: policy.normalized(),
            state: Mutex::new(LedgerState::default()),
        }
    }

    pub fn policy(&self) -> &ConnectionPolicy {
        &self.policy
    }

    fn state(&self) -> std::sync::MutexGuard<'_, LedgerState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Reserves `connections` for `key`, or refuses with the typed error.
    ///
    /// Refusal order is tenant-share first (a single tenant can never eat the
    /// deployment budget), then capacity, then pool-cardinality — the caller
    /// may evict an idle pool and retry after any of them.
    pub fn reserve(
        self: &Arc<Self>,
        key: &PoolKey,
        connections: usize,
    ) -> Result<ConnectionPermit, ConnectionBudgetError> {
        if connections == 0 {
            return Err(ConnectionBudgetError::new(
                BudgetRefusal::TenantShare,
                self.policy.per_key_capacity(),
                0,
                0,
            ));
        }

        let mut state = self.state();
        let held_by_key = *state.leases.get(key).unwrap_or(&0);

        let per_key_capacity = self.policy.per_key_capacity();
        if held_by_key + connections > per_key_capacity {
            drop(state);
            return Err(self.refuse(
                key,
                ConnectionBudgetError::new(
                    BudgetRefusal::TenantShare,
                    per_key_capacity,
                    held_by_key,
                    connections,
                ),
            ));
        }

        if held_by_key == 0 && state.leases.len() >= self.policy.max_tenant_pools {
            let in_use = state.leases.len();
            drop(state);
            return Err(self.refuse(
                key,
                ConnectionBudgetError::new(
                    BudgetRefusal::PoolCacheFull,
                    self.policy.max_tenant_pools,
                    in_use,
                    1,
                ),
            ));
        }

        let capacity = self.policy.tenant_capacity();
        if state.reserved + connections > capacity {
            let in_use = state.reserved;
            drop(state);
            return Err(self.refuse(
                key,
                ConnectionBudgetError::new(BudgetRefusal::Capacity, capacity, in_use, connections),
            ));
        }

        state.reserved += connections;
        let total = state.leases.entry(key.clone()).or_insert(0);
        *total += connections;
        state.acquisitions += 1;
        state.peak = state.peak.max(state.reserved);
        drop(state);

        Ok(ConnectionPermit {
            budget: Arc::clone(self),
            key: key.clone(),
            connections,
        })
    }

    /// Returns `connections` for `key` to the ledger. Called only by
    /// [`ConnectionPermit::drop`].
    fn release(&self, key: &PoolKey, connections: usize) {
        let mut state = self.state();
        let remaining = match state.leases.get_mut(key) {
            Some(held) if *held > connections => {
                *held -= connections;
                *held
            }
            Some(_) => {
                state.leases.remove(key);
                0
            }
            None => 0,
        };
        state.reserved = state.reserved.saturating_sub(connections);
        if remaining == 0 {
            state.refusals_by_key.retain(|(held, _, _)| held != key);
        }
    }

    /// Records an eviction performed by a pool cache.
    pub fn note_eviction(&self) {
        self.state().evictions += 1;
    }

    /// Records how long an admission waited for an idle pool to be reclaimed.
    pub fn note_admission_wait(&self, waited: Duration) {
        let mut state = self.state();
        state.admission_waits += 1;
        state.admission_wait_us += u64::try_from(waited.as_micros()).unwrap_or(u64::MAX);
    }

    /// Records a pool checkout failure (usually an acquisition timeout).
    pub fn note_checkout_failure(&self) {
        self.state().checkout_failures += 1;
    }

    /// Consumes the last refusal recorded for `key`. The pool factory records
    /// it while admitting; the HTTP layer reads it right after to answer with
    /// `503` + `db_connection_budget_exhausted` instead of a generic failure.
    pub fn take_refusal(&self, key: &PoolKey) -> Option<ConnectionBudgetError> {
        let mut state = self.state();
        let position = state
            .refusals_by_key
            .iter()
            .position(|(held, _, _)| held == key)?;
        let (_, error, recorded_at) = state.refusals_by_key.remove(position)?;
        if recorded_at.elapsed() > REFUSAL_TTL {
            return None;
        }
        Some(error)
    }

    /// Forgets the last refusal recorded for `key` (used when a retry after
    /// eviction succeeds, so a stale refusal never surfaces on a later call).
    pub fn clear_refusal(&self, key: &PoolKey) {
        let mut state = self.state();
        state.refusals_by_key.retain(|(held, _, _)| held != key);
    }

    pub fn snapshot(&self) -> ConnectionBudgetSnapshot {
        let state = self.state();
        ConnectionBudgetSnapshot {
            total_connections: self.policy.total_connections,
            reserved_connections: self.policy.reserved_connections,
            main_pool_connections: self.policy.main_pool_connections,
            tenant_capacity: self.policy.tenant_capacity(),
            tenant_pool_connections: self.policy.tenant_pool_connections,
            reader_stash_connections: self.policy.reader_stash_connections,
            tenant_connections: state.reserved,
            tenant_pools: state.leases.len(),
            max_tenant_pools: self.policy.max_tenant_pools,
            peak_tenant_connections: state.peak,
            acquisitions: state.acquisitions,
            refusals: state.refusals,
            evictions: state.evictions,
            admission_waits: state.admission_waits,
            admission_wait_us: state.admission_wait_us,
            checkout_failures: state.checkout_failures,
            last_refusal_reason: state
                .refusals_by_key
                .back()
                .map(|(_, error, _)| error.reason().to_string()),
        }
    }

    fn refuse(&self, key: &PoolKey, error: ConnectionBudgetError) -> ConnectionBudgetError {
        let mut state = self.state();
        state.refusals += 1;
        state
            .refusals_by_key
            .push_back((key.clone(), error.clone(), Instant::now()));
        while state.refusals_by_key.len() > MAX_TRACKED_REFUSALS {
            state.refusals_by_key.pop_front();
        }
        drop(state);
        log::warn!(
            target: "gb.db_budget",
            "event=tenant_pool_refused code={} reason={} limit={} in_use={} requested={}",
            error.code(),
            error.reason(),
            error.limit,
            error.in_use,
            error.requested
        );
        error
    }
}

/// RAII lease. Dropping it returns the connections to the budget — including
/// when a pool build fails, so a failed admission never leaks capacity.
#[derive(Debug)]
pub struct ConnectionPermit {
    budget: Arc<ConnectionBudget>,
    key: PoolKey,
    connections: usize,
}

impl ConnectionPermit {
    pub fn connections(&self) -> usize {
        self.connections
    }

    pub fn key(&self) -> &PoolKey {
        &self.key
    }
}

impl Drop for ConnectionPermit {
    fn drop(&mut self) {
        self.budget.release(&self.key, self.connections);
    }
}

static GLOBAL: OnceLock<Arc<ConnectionBudget>> = OnceLock::new();

/// The one budget this process enforces. Created on first use from
/// [`ConnectionPolicy::from_env`].
pub fn global() -> &'static Arc<ConnectionBudget> {
    GLOBAL.get_or_init(|| {
        let policy = ConnectionPolicy::from_env();
        log::info!(
            target: "gb.db_budget",
            "event=db_budget_ready total={} reserved={} tenant_capacity={} per_pool={} max_pools={}",
            policy.total_connections,
            policy.reserved_connections,
            policy.tenant_capacity(),
            policy.tenant_pool_connections,
            policy.max_tenant_pools
        );
        Arc::new(ConnectionBudget::new(policy))
    })
}

/// Consumes the last refusal recorded for `key` in the global budget.
pub fn take_refusal(key: &PoolKey) -> Option<ConnectionBudgetError> {
    global().take_refusal(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn budget(total: usize, reserved: usize, per_key: usize, max_pools: usize) -> Arc<ConnectionBudget> {
        let policy = ConnectionPolicy {
            total_connections: total,
            reserved_connections: reserved,
            main_pool_connections: 1,
            tenant_pool_connections: per_key,
            reader_stash_connections: 1,
            max_tenant_pools: max_pools,
        }
        .normalized();
        Arc::new(ConnectionBudget::new(policy))
    }

    #[test]
    fn a_permit_returns_its_connections_on_drop() {
        let budget = budget(20, 5, 3, 8);
        let permit = budget.reserve(&PoolKey::bot(uuid::Uuid::nil()), 3);
        assert!(permit.is_ok(), "first lease must fit");
        assert_eq!(budget.snapshot().tenant_connections, 3);
        drop(permit);
        assert_eq!(budget.snapshot().tenant_connections, 0);
        assert_eq!(budget.snapshot().tenant_pools, 0);
    }

    #[test]
    fn the_per_key_share_is_enforced_before_capacity() {
        let budget = budget(100, 5, 3, 8);
        let key = PoolKey::reader("bot_default_x");
        let first = budget.reserve(&key, 3);
        assert!(first.is_ok());
        match budget.reserve(&key, 1) {
            Ok(_) => panic!("a fourth connection must exceed the per-key share"),
            Err(error) => {
                assert_eq!(error.reason(), "tenant_share");
                assert_eq!(error.code(), "db_connection_budget_exhausted");
            }
        }
    }

    #[test]
    fn the_database_name_never_carries_credentials() {
        assert_eq!(
            database_name_from_url("postgres://user:secret@db:5432/bot_default_x?sslmode=require"),
            Some("bot_default_x".to_string())
        );
        assert_eq!(database_name_from_url("postgres://user:secret@db:5432/"), None);
        assert_eq!(database_name_from_url("not a url"), None);
    }
}
