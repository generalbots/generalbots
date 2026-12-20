//! Coordination adapters for distributed General Bots roles.
//!
//! Every adapter here has an in-process default that keeps `--role all`
//! behavior local and a durable/PostgreSQL schema in the migrations directory
//! for distributed roles. No adapter requires a message broker or Kubernetes.

pub(crate) fn lock<T>(
    mutex: &std::sync::Mutex<T>,
) -> std::sync::MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

pub mod auth;
pub mod cell;
pub mod cell_auth;
pub mod capacity;
pub mod cluster;
pub mod compat;
pub mod connection_tier;
pub mod delivery;
pub mod dispatch;
pub mod edge;
pub mod outbox;
pub mod partitioned_outbox;
pub mod placement;
pub mod runs;
pub mod runtime;
pub mod scheduler;
pub mod sharded_placement;
pub mod schema;
pub mod surfaces;
