//! Contract tests for the deployment-wide connection budget (#3281).
//!
//! They exercise the *public* budget and pool-cache API the server uses, with
//! pools that never connect: `r2d2::Pool::builder().build_unchecked` creates
//! the pool object without opening a socket, so the accounting, LRU eviction
//! and the "a live query is never evicted" rule are all tested without a
//! database.

use botcore::db_budget::{
    CachedPoolHandle, ConnectionBudget, ConnectionBudgetError, ConnectionPolicy, PoolCache,
    PoolCacheError,
};
use diesel::r2d2::{ConnectionManager, Pool};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

type FakePool = Pool<ConnectionManager<diesel::PgConnection>>;

/// A pool object that never opens a connection, so no database is needed.
fn detached_pool() -> FakePool {
    let manager = ConnectionManager::<diesel::PgConnection>::new(
        "postgres://gb:gb@127.0.0.1:1/gb_budget_test",
    );
    Pool::builder()
        .max_size(5)
        .min_idle(Some(0))
        .build_unchecked(manager)
}

/// Handle whose liveness the test controls, so the eviction branch that must
/// skip a checked-out pool is reachable without a live query.
struct FakeHandle {
    pool: FakePool,
    idle: AtomicBool,
}

impl FakeHandle {
    fn new(idle: bool) -> Arc<Self> {
        Arc::new(Self {
            pool: detached_pool(),
            idle: AtomicBool::new(idle),
        })
    }
}

impl CachedPoolHandle for FakeHandle {
    fn pool(&self) -> &FakePool {
        &self.pool
    }

    fn is_idle(&self) -> bool {
        self.idle.load(Ordering::SeqCst)
    }
}

/// total 16, reserved 1 → tenant capacity 15; one pool = 5 connections.
fn policy(max_pools: usize) -> ConnectionPolicy {
    ConnectionPolicy {
        total_connections: 16,
        reserved_connections: 1,
        main_pool_connections: 1,
        tenant_pool_connections: 5,
        reader_stash_connections: 1,
        max_tenant_pools: max_pools,
    }
    .normalized()
}

fn refusal(result: Result<FakePool, PoolCacheError>) -> ConnectionBudgetError {
    match result {
        Ok(_) => panic!("expected the budget to refuse this pool"),
        Err(PoolCacheError::Budget(error)) => error,
        Err(PoolCacheError::Build(message)) => panic!("unexpected build error: {message}"),
    }
}

#[test]
fn n_tenants_fit_and_the_next_one_is_refused_with_the_typed_error() {
    // Capacity is 15 connections = 3 pools of 5. All three tenants are busy
    // (their pools have a live connection), so nothing may be reclaimed: the
    // fourth activation is the refusal the issue describes.
    let budget = Arc::new(ConnectionBudget::new(policy(8)));
    let cache: PoolCache<u32> = PoolCache::new(Arc::clone(&budget), "test");

    for tenant in 0..3u32 {
        let result = cache.insert(tenant, FakeHandle::new(false), 5);
        assert!(result.is_ok(), "tenant {tenant} must fit the budget");
    }
    assert_eq!(cache.len(), 3);
    assert_eq!(budget.snapshot().tenant_connections, 15);

    let error = refusal(cache.get_or_create(3, 5, || Ok(detached_pool())));
    assert_eq!(error.code(), "db_connection_budget_exhausted");
    assert_eq!(error.reason(), "capacity");
    assert_eq!(error.limit, 15);
    assert_eq!(error.in_use, 15);
    assert_eq!(budget.snapshot().refusals, 1);
    assert_eq!(cache.len(), 3, "a refused pool is never cached");
}

#[test]
fn an_idle_pool_is_evicted_and_its_slot_reused() {
    // Capacity (not cardinality) binds here: the fourth tenant is admitted
    // only because the least-recently-used idle pool is reclaimed.
    let budget = Arc::new(ConnectionBudget::new(policy(8)));
    let cache: PoolCache<u32> = PoolCache::new(Arc::clone(&budget), "test");

    for tenant in 1..=3u32 {
        assert!(cache.get_or_create(tenant, 5, || Ok(detached_pool())).is_ok());
    }
    assert_eq!(budget.snapshot().tenant_connections, 15);

    assert!(cache.get_or_create(4, 5, || Ok(detached_pool())).is_ok());
    assert_eq!(budget.snapshot().evictions, 1);
    assert_eq!(budget.snapshot().tenant_pools, 3);
    assert_eq!(budget.snapshot().tenant_connections, 15);
    assert!(cache.get(&1).is_none(), "the least-recently-used pool is gone");
    assert!(cache.get(&4).is_some(), "the admitted pool is cached");
}

#[test]
fn a_pool_with_a_live_query_is_never_evicted() {
    let budget = Arc::new(ConnectionBudget::new(policy(1)));
    let cache: PoolCache<u32> = PoolCache::new(Arc::clone(&budget), "test");

    // Busy: a connection is checked out, so the cache must not drop it.
    assert!(cache.insert(1, FakeHandle::new(false), 5).is_ok());
    let error = refusal(cache.get_or_create(2, 5, || Ok(detached_pool())));
    assert_eq!(error.code(), "db_connection_budget_exhausted");
    assert_eq!(error.reason(), "pool_cache_full");
    assert_eq!(budget.snapshot().evictions, 0, "nothing was reclaimed");
    assert!(cache.get(&1).is_some(), "the busy pool is still cached");
    assert_eq!(budget.snapshot().tenant_connections, 5);
}

#[test]
fn counters_match_reality_as_pools_are_dropped_and_cleared() {
    let budget = Arc::new(ConnectionBudget::new(policy(8)));
    let cache: PoolCache<u32> = PoolCache::new(Arc::clone(&budget), "test");

    for tenant in 0..3u32 {
        assert!(cache.insert(tenant, FakeHandle::new(true), 5).is_ok());
    }
    let snapshot = budget.snapshot();
    assert_eq!(snapshot.tenant_pools, 3);
    assert_eq!(snapshot.tenant_connections, 15);
    assert_eq!(snapshot.acquisitions, 3);
    assert_eq!(snapshot.peak_tenant_connections, 15);

    // Removing one pool returns exactly its connections.
    assert!(cache.remove(&0));
    let snapshot = budget.snapshot();
    assert_eq!(snapshot.tenant_pools, 2);
    assert_eq!(snapshot.tenant_connections, 10);

    // Clearing the cache returns the rest; the ledger is back to zero.
    cache.clear();
    let snapshot = budget.snapshot();
    assert_eq!(snapshot.tenant_pools, 0);
    assert_eq!(snapshot.tenant_connections, 0);
    assert_eq!(budget.snapshot().peak_tenant_connections, 15);
}

#[test]
fn the_refusal_is_recorded_per_tenant_and_consumed_once() {
    let budget = Arc::new(ConnectionBudget::new(policy(8)));
    let cache: PoolCache<u32> = PoolCache::new(Arc::clone(&budget), "test");
    for tenant in 1..=3u32 {
        assert!(cache.insert(tenant, FakeHandle::new(false), 5).is_ok());
    }
    let _ = refusal(cache.get_or_create(7, 5, || Ok(detached_pool())));

    let key = botcore::db_budget::PoolKey::new("test:7");
    let recorded = budget.take_refusal(&key);
    assert!(recorded.is_some(), "the refusal must be reachable by key");
    if let Some(recorded) = recorded {
        assert_eq!(recorded.reason(), "capacity");
    }
    assert!(
        budget.take_refusal(&key).is_none(),
        "a refusal is consumed once and never leaks to another request"
    );
}
