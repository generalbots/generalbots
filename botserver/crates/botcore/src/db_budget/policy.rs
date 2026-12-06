//! Deployment-wide connection policy (#3281).
//!
//! One process = one deployment, so every PostgreSQL connection this process
//! may hold — the main pool, the per-tenant pools, the read-only reader stash
//! and the on-demand project/dev pools — is charged against a single budget
//! derived from the environment:
//!
//! | variable | default | meaning |
//! |----------|---------|---------|
//! | `GB_DB_MAX_CONNECTIONS` | `100` | connections this process may hold in total |
//! | `GB_DB_RESERVED_CONNECTIONS` | `55` | kept for the main pool + admin/background work |
//! | `GB_DB_MAIN_POOL_CONNECTIONS` | `50` | `max_size` of the process-wide main pool |
//! | `GB_DB_TENANT_POOL_CONNECTIONS` | `5` | `max_size` of one tenant/project pool and the cap for one tenant key |
//! | `GB_DB_READER_STASH_CONNECTIONS` | `2` | idle read-only clients kept per tenant database |
//! | `GB_DB_MAX_TENANT_POOLS` | `24` | cached tenant/project pools (LRU-bounded) |
//!
//! Defaults are deliberately conservative: they match PostgreSQL's own
//! default `max_connections = 100`, so a fresh install never needs a server
//! setting change to stay inside its own budget. A tenant's maximum footprint
//! is one r2d2 pool (`GB_DB_TENANT_POOL_CONNECTIONS`) plus its read-only
//! stash (`GB_DB_READER_STASH_CONNECTIONS`) — 7 connections by default.
//!
//! ## PostgreSQL `max_connections` and replicas
//!
//! The budget is **per process**. If `R` botserver replicas share one
//! PostgreSQL server, the cluster-wide demand is `R × GB_DB_MAX_CONNECTIONS`,
//! and superuser-reserved slots plus foreign clients (pgAdmin, migrations,
//! monitoring) must fit in the rest. Size it as:
//!
//! ```text
//! GB_DB_MAX_CONNECTIONS = (max_connections - superuser_reserved - other_clients) / replicas
//! ```
//!
//! Replica scaling therefore multiplies the budget on purpose (each replica
//! is refused on its own), never by accident: a replica that cannot fit is
//! refused with `db_connection_budget_exhausted` instead of silently opening
//! connections until PostgreSQL refuses everyone.

use std::env;

const DEFAULT_TOTAL_CONNECTIONS: usize = 100;
const DEFAULT_RESERVED_CONNECTIONS: usize = 55;
const DEFAULT_MAIN_POOL_CONNECTIONS: usize = 50;
const DEFAULT_TENANT_POOL_CONNECTIONS: usize = 5;
const DEFAULT_READER_STASH_CONNECTIONS: usize = 2;
const DEFAULT_MAX_TENANT_POOLS: usize = 24;

/// Resolved connection policy for this process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionPolicy {
    /// Connections this process may hold in total.
    pub total_connections: usize,
    /// Connections kept for the main pool and administrative/background work.
    pub reserved_connections: usize,
    /// `max_size` of the process-wide main pool.
    pub main_pool_connections: usize,
    /// `max_size` of one tenant/project pool, and the per-key connection cap.
    pub tenant_pool_connections: usize,
    /// Idle read-only clients kept per tenant database.
    pub reader_stash_connections: usize,
    /// How many tenant/project pools (budget leases) may be cached at once.
    pub max_tenant_pools: usize,
}

impl Default for ConnectionPolicy {
    fn default() -> Self {
        Self {
            total_connections: DEFAULT_TOTAL_CONNECTIONS,
            reserved_connections: DEFAULT_RESERVED_CONNECTIONS,
            main_pool_connections: DEFAULT_MAIN_POOL_CONNECTIONS,
            tenant_pool_connections: DEFAULT_TENANT_POOL_CONNECTIONS,
            reader_stash_connections: DEFAULT_READER_STASH_CONNECTIONS,
            max_tenant_pools: DEFAULT_MAX_TENANT_POOLS,
        }
        .normalized()
    }
}

impl ConnectionPolicy {
    /// Reads the `GB_DB_*` variables; invalid values fall back to the
    /// defaults with one warning instead of aborting boot.
    pub fn from_env() -> Self {
        Self {
            total_connections: read_usize(
                "GB_DB_MAX_CONNECTIONS",
                DEFAULT_TOTAL_CONNECTIONS,
            ),
            reserved_connections: read_usize(
                "GB_DB_RESERVED_CONNECTIONS",
                DEFAULT_RESERVED_CONNECTIONS,
            ),
            main_pool_connections: read_usize(
                "GB_DB_MAIN_POOL_CONNECTIONS",
                DEFAULT_MAIN_POOL_CONNECTIONS,
            ),
            tenant_pool_connections: read_usize(
                "GB_DB_TENANT_POOL_CONNECTIONS",
                DEFAULT_TENANT_POOL_CONNECTIONS,
            ),
            reader_stash_connections: read_usize(
                "GB_DB_READER_STASH_CONNECTIONS",
                DEFAULT_READER_STASH_CONNECTIONS,
            ),
            max_tenant_pools: read_usize("GB_DB_MAX_TENANT_POOLS", DEFAULT_MAX_TENANT_POOLS),
        }
        .normalized()
    }

    /// Clamps an operator-supplied policy into a self-consistent shape: the
    /// reservation always covers the main pool, always leaves room for at
    /// least one tenant connection, and every pool class has a floor of one.
    pub fn normalized(mut self) -> Self {
        self.total_connections = self.total_connections.max(2);
        self.tenant_pool_connections = self.tenant_pool_connections.max(1);
        self.reader_stash_connections = self
            .reader_stash_connections
            .min(self.tenant_pool_connections);
        self.main_pool_connections = self.main_pool_connections.max(1);
        // The reservation must cover the main pool and still leave at least
        // one tenant connection inside the total.
        let ceiling = self.total_connections.saturating_sub(1);
        self.reserved_connections = self
            .reserved_connections
            .min(ceiling)
            .max(self.main_pool_connections.min(ceiling));
        self.max_tenant_pools = self.max_tenant_pools.max(1);
        self
    }

    /// Connections tenant pools, project pools and reader stashes may use
    /// together. Always at least one once the policy is normalized.
    pub fn tenant_capacity(&self) -> usize {
        self.total_connections
            .saturating_sub(self.reserved_connections)
    }

    /// Upper bound for one tenant key (its pool or its reader stash).
    pub fn per_key_capacity(&self) -> usize {
        self.tenant_pool_connections
    }
}

fn read_usize(name: &str, default: usize) -> usize {
    match env::var(name) {
        Ok(raw) => match raw.trim().parse::<usize>() {
            Ok(value) => value,
            Err(_) => {
                log::warn!("db_budget: {name} is not a positive integer, using {default}");
                default
            }
        },
        Err(_) => default,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_leave_room_for_tenants_and_cover_the_main_pool() {
        let policy = ConnectionPolicy::default();
        assert!(policy.reserved_connections >= policy.main_pool_connections);
        assert!(policy.tenant_capacity() >= policy.tenant_pool_connections);
        assert_eq!(policy.tenant_capacity(), 45);
    }

    #[test]
    fn a_reservation_larger_than_the_total_is_clamped() {
        let policy = ConnectionPolicy {
            total_connections: 10,
            reserved_connections: 90,
            main_pool_connections: 4,
            tenant_pool_connections: 3,
            reader_stash_connections: 3,
            max_tenant_pools: 4,
        }
        .normalized();
        assert_eq!(policy.total_connections, 10);
        assert_eq!(policy.reserved_connections, 9);
        assert_eq!(policy.tenant_capacity(), 1);
    }

    #[test]
    fn a_reservation_smaller_than_the_main_pool_is_raised() {
        let policy = ConnectionPolicy {
            total_connections: 100,
            reserved_connections: 5,
            main_pool_connections: 50,
            ..ConnectionPolicy::default()
        }
        .normalized();
        assert_eq!(policy.reserved_connections, 50);
    }

    #[test]
    fn the_reader_stash_never_exceeds_the_per_key_capacity() {
        let policy = ConnectionPolicy {
            total_connections: 100,
            reserved_connections: 55,
            main_pool_connections: 50,
            tenant_pool_connections: 2,
            reader_stash_connections: 9,
            max_tenant_pools: 4,
        }
        .normalized();
        assert_eq!(policy.reader_stash_connections, 2);
    }
}
