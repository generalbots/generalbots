//! Deployment-wide PostgreSQL connection budget (#3281).
//!
//! Before this module, each bot database received its own `r2d2` pool with
//! `max_size(5)` and those pools were cached per bot, forever, independently
//! of PostgreSQL's real capacity: activating enough tenants pushed the server
//! past `max_connections` and *unrelated* work (login, chat, history) started
//! timing out against the main pool.
//!
//! Now one ledger owns every tenant connection:
//!
//! - the policy lives in [`ConnectionPolicy`] (see its docs for the `GB_DB_*`
//!   variables, the defaults and the replica arithmetic);
//! - [`ConnectionBudget`] reserves capacity *before* a pool opens and returns
//!   it when the last handle drops — a refusal is a typed
//!   [`ConnectionBudgetError`] (`db_connection_budget_exhausted`), never a
//!   silent extra connection;
//! - [`PoolCache`] bounds pool cardinality (LRU) and reclaims only pools with
//!   no checked-out connection, so a live query is never evicted mid-flight;
//! - [`ConnectionBudgetSnapshot`] exposes counts for observability (sizes
//!   and reasons only — never a tenant identifier or a DSN).
//!
//! A lease covers the pool object for its whole life. Evicting an idle pool
//! returns its slot immediately; if a request still holds a clone of that
//! pool, its (idle) connections close when the last handle drops. That
//! overlap is idle-only by construction — a checked-out connection always
//! keeps the pool out of the eviction candidates.
//!
//! Query behaviour and tenant isolation are untouched: the budget decides
//! *whether a pool may exist*, never which rows a tenant can see.

mod error;
mod ledger;
mod policy;
mod pool_cache;

pub use error::{BudgetRefusal, ConnectionBudgetError};
pub use ledger::{
    database_name_from_url, global, take_refusal, ConnectionBudget, ConnectionBudgetSnapshot,
    ConnectionPermit, PoolKey,
};
pub use policy::ConnectionPolicy;
pub use pool_cache::{
    database_pools, CachedPoolHandle, PoolCache, PoolCacheError, R2d2PoolHandle,
};
