//! Bounded, budget-aware cache of tenant/project database pools (#3281).
//!
//! A cached pool holds a [`ConnectionPermit`] for its full `max_size`, so the
//! deployment budget always reflects the connections a live pool may open —
//! idle or not. When the budget is exhausted the cache first reclaims the
//! least-recently-used pool that is genuinely idle (`r2d2` reports no
//! checked-out connection), which drops it and returns its connections to the
//! budget. A pool with a live query is never reclaimed: dropping a pool
//! mid-flight would hand the query a closed connection, so `is_idle` is the
//! gate and an in-flight pool is simply skipped.

use super::error::ConnectionBudgetError;
use super::ledger::{global, ConnectionBudget, ConnectionPermit, PoolKey};
use crate::shared::utils::DbPool;
use std::collections::HashMap;
use std::fmt;
use std::hash::Hash;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

/// Why a pool could not be served.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PoolCacheError {
    /// The deployment connection budget refused the pool.
    Budget(ConnectionBudgetError),
    /// The pool itself could not be built.
    Build(String),
}

impl PoolCacheError {
    /// The typed refusal, when the budget caused the failure.
    pub fn refusal(&self) -> Option<&ConnectionBudgetError> {
        match self {
            Self::Budget(error) => Some(error),
            Self::Build(_) => None,
        }
    }
}

impl fmt::Display for PoolCacheError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Budget(error) => error.fmt(f),
            Self::Build(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for PoolCacheError {}

/// A cached pool plus the liveness question the cache needs to answer.
///
/// Production uses [`R2d2PoolHandle`]. The trait exists so eviction can be
/// exercised without a database: the contract under test is exactly "a pool
/// that reports a live connection is never reclaimed".
pub trait CachedPoolHandle: Send + Sync {
    fn pool(&self) -> &DbPool;

    /// `true` when no connection is checked out (safe to reclaim).
    fn is_idle(&self) -> bool;
}

/// Production handle: idle means r2d2 holds no checked-out connection.
#[derive(Debug)]
pub struct R2d2PoolHandle(DbPool);

impl R2d2PoolHandle {
    pub fn new(pool: DbPool) -> Self {
        Self(pool)
    }
}

impl CachedPoolHandle for R2d2PoolHandle {
    fn pool(&self) -> &DbPool {
        &self.0
    }

    fn is_idle(&self) -> bool {
        let state = self.0.state();
        state.connections == state.idle_connections
    }
}

struct Entry {
    handle: Arc<dyn CachedPoolHandle>,
    /// The connections this entry holds in the ledger; released in `Drop` so a
    /// re-admission of the same tenant sees the slot as free.
    permit: Option<ConnectionPermit>,
    last_used: u64,
}

impl Drop for Entry {
    fn drop(&mut self) {
        // Return the connections before the pool handle goes away, so an
        // eviction followed by an admission cannot transiently over-reserve.
        drop(self.permit.take());
    }
}

/// LRU-bounded pool cache charged against one [`ConnectionBudget`].
pub struct PoolCache<K> {
    budget: Arc<ConnectionBudget>,
    prefix: &'static str,
    entries: Mutex<HashMap<K, Entry>>,
    tick: AtomicU64,
}

impl<K> PoolCache<K>
where
    K: Eq + Hash + Clone + fmt::Display + Send + Sync,
{
    pub fn new(budget: Arc<ConnectionBudget>, prefix: &'static str) -> Self {
        Self {
            budget,
            prefix,
            entries: Mutex::new(HashMap::new()),
            tick: AtomicU64::new(1),
        }
    }

    pub fn len(&self) -> usize {
        self.entries().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Returns a cached pool and marks it as recently used.
    pub fn get(&self, key: &K) -> Option<DbPool> {
        let mut entries = self.entries();
        let entry = entries.get_mut(key)?;
        entry.last_used = self.next_tick();
        Some(entry.handle.pool().clone())
    }

    /// Returns the cached pool for `key`, or admits, builds and caches a new
    /// one. The budget is charged before `build` runs and returned if it
    /// fails, so a failed admission never leaks capacity.
    pub fn get_or_create(
        &self,
        key: K,
        connections: usize,
        build: impl FnOnce() -> Result<DbPool, String>,
    ) -> Result<DbPool, PoolCacheError> {
        if let Some(pool) = self.get(&key) {
            return Ok(pool);
        }

        let budget_key = self.budget_key(&key);
        let started = Instant::now();
        let mut reclaimed = false;
        let permit = loop {
            match self.budget.reserve(&budget_key, connections) {
                Ok(permit) => break permit,
                Err(error) => {
                    if !self.evict_one_idle(Some(&key)) {
                        return Err(PoolCacheError::Budget(error));
                    }
                    reclaimed = true;
                }
            }
        };
        if reclaimed {
            self.budget.note_admission_wait(started.elapsed());
        }
        // A refusal recorded before the eviction must not surface later.
        self.budget.clear_refusal(&budget_key);

        let pool = match build() {
            Ok(pool) => pool,
            Err(message) => {
                // `permit` drops here, returning the reservation.
                return Err(PoolCacheError::Build(message));
            }
        };
        self.store(key, Arc::new(R2d2PoolHandle::new(pool.clone())), permit);
        Ok(pool)
    }

    /// Inserts an externally built handle. Production goes through
    /// [`Self::get_or_create`]; tests inject a fake handle to force the
    /// "busy pool is not evicted" branch without a database.
    pub fn insert(
        &self,
        key: K,
        handle: Arc<dyn CachedPoolHandle>,
        connections: usize,
    ) -> Result<(), PoolCacheError> {
        let permit = self
            .budget
            .reserve(&self.budget_key(&key), connections)
            .map_err(PoolCacheError::Budget)?;
        self.store(key, handle, permit);
        Ok(())
    }

    /// Drops one cached pool and returns its connections to the budget.
    pub fn remove(&self, key: &K) -> bool {
        // The permit is released after the map lock is gone.
        let removed = self.entries().remove(key);
        removed.is_some()
    }

    /// Drops every cached pool (used when a tenant database is recreated).
    pub fn clear(&self) {
        let drained = {
            let mut entries = self.entries();
            std::mem::take(&mut *entries)
        };
        drop(drained);
    }

    fn store(&self, key: K, handle: Arc<dyn CachedPoolHandle>, permit: ConnectionPermit) {
        let last_used = self.next_tick();
        let replaced = self.entries().insert(
            key,
            Entry {
                handle,
                permit: Some(permit),
                last_used,
            },
        );
        drop(replaced);
    }

    /// Reclaims the least-recently-used idle pool other than `keep`.
    /// Returns `false` when every pool has a connection in flight.
    fn evict_one_idle(&self, keep: Option<&K>) -> bool {
        let victim = {
            let entries = self.entries();
            let mut victim: Option<(&K, u64)> = None;
            for (key, entry) in entries.iter() {
                if keep == Some(key) || !entry.handle.is_idle() {
                    continue;
                }
                match victim {
                    Some((_, last_used)) if last_used <= entry.last_used => {}
                    _ => victim = Some((key, entry.last_used)),
                }
            }
            victim.map(|(key, _)| key.clone())
        };
        let Some(victim) = victim else {
            return false;
        };
        // The victim's permit is released after the map lock is gone.
        let removed = self.entries().remove(&victim);
        if removed.is_some() {
            self.budget.note_eviction();
            true
        } else {
            false
        }
    }

    fn budget_key(&self, key: &K) -> PoolKey {
        PoolKey::new(format!("{}:{key}", self.prefix))
    }

    fn next_tick(&self) -> u64 {
        self.tick.fetch_add(1, Ordering::Relaxed)
    }

    fn entries(&self) -> std::sync::MutexGuard<'_, HashMap<K, Entry>> {
        self.entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

static AUX_POOLS: OnceLock<PoolCache<String>> = OnceLock::new();

/// Process-wide cache for on-demand project and dev-twin database pools,
/// charged against the same deployment budget as the bot pools.
pub fn database_pools() -> &'static PoolCache<String> {
    AUX_POOLS.get_or_init(|| PoolCache::new(Arc::clone(global()), "db"))
}
