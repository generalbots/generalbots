//! `edge_ha` — high-availability rendering of the three edge services
//! (epic #3123, issue #3164).
//!
//! The generated stack configs of #3108/#3109/#3110 describe **one** replica of
//! each service: one `reverse_proxy 127.0.0.1:<port>` per site, one `A` record
//! per host, and a LiveKit `config.yaml` with no coordination. A second replica
//! therefore had nowhere to be declared, and the first dead replica answered a
//! public request with `502` instead of being drained.
//!
//! This module adds the HA shape without changing the single-replica output:
//!
//! | Service | Single replica (unchanged) | More than one replica |
//! |---------|---------------------------|-----------------------|
//! | Caddy | `proxy_config::render_caddyfile` | [`render_caddyfile_ha`]: every replica listed, active health probe, passive 5xx ejection, `lb_try_duration` retry, dial/header timeouts, streaming flush, body limit, admin allow-list, login-only `/login` and `/signup` |
//! | CoreDNS | `dns_config::render_zone` | [`render_zone_replicas`]: one `A` record per replica of a role, i.e. a real round-robin RRset |
//! | LiveKit | `meet_config::render_meet_config` | [`render_meet_config_ha`]: a `redis:` coordination block (rooms are known on every node) plus the readiness signal to probe |
//!
//! Everything is configuration: no address, certificate or credential is
//! embedded here. Replicas are passed in as a [`ReplicaSet`], so the same
//! renderer serves a one-host install and a two-host cluster.
//!
//! `#3242` removed the environment fallbacks from the LiveKit secrets, so the
//! HA inputs follow the same rule: the caller resolves the Redis address and
//! the TURN material from Vault and passes them in. Nothing in this module
//! reads `std::env`.
//!
//! The output is plain text that the existing writers can persist; a structural
//! validator lives next to each renderer ([`validate_caddyfile_ha`],
//! [`validate_zone`], [`validate_meet_ha`]) so a renderer bug fails before a
//! working file is replaced. `scripts/check_edge_configs.py` runs the same
//! checks over the committed fixtures, and `caddy validate` when a `caddy`
//! binary is available.

use crate::infra_defaults::{InfraDefaults, ServiceRole};

mod caddy;
mod meet;
mod write;
mod zone;

pub use caddy::{render_caddyfile_ha, validate_caddyfile_ha, CaddyHa};
pub use meet::{
    probe_url, render_meet_config_ha, validate_meet_ha, MeetHa, MEET_READY_PATH, MEET_READY_STATUS,
};
pub use write::{write_generated, GeneratedWrite};
pub use zone::{render_zone_replicas, serial_now, validate_zone};

/// One service role and the addresses it is reachable on, in failover order.
///
/// The first address is the preferred replica for `lb_policy first`; the zone
/// renderer sorts the set so two nodes that discover the same members emit the
/// same bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicaSet {
    roles: Vec<RoleReplicas>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RoleReplicas {
    role: ServiceRole,
    addresses: Vec<String>,
}

impl ReplicaSet {
    /// One address per role, taken from the generated tenant defaults: the
    /// single-replica install every fresh host starts as.
    #[must_use]
    pub fn from_defaults(defaults: &InfraDefaults) -> Self {
        let roles = defaults
            .hosts
            .iter()
            .map(|host| RoleReplicas {
                role: host.role,
                addresses: vec![host.address.clone()],
            })
            .collect();
        Self { roles }
    }

    /// Builder form of [`Self::push`], for a literal replica list.
    #[must_use]
    pub fn with_replica(mut self, role: ServiceRole, address: &str) -> Self {
        self.push(role, address);
        self
    }

    /// Add one replica. A duplicate and an empty address are ignored, so a
    /// caller may hand in the same inventory twice.
    pub fn push(&mut self, role: ServiceRole, address: &str) -> &mut Self {
        let address = address.trim();
        if address.is_empty() {
            return self;
        }
        match self.roles.iter_mut().find(|entry| entry.role == role) {
            Some(entry) => {
                if !entry.addresses.iter().any(|known| known == address) {
                    entry.addresses.push(address.to_string());
                }
            }
            None => self.roles.push(RoleReplicas {
                role,
                addresses: vec![address.to_string()],
            }),
        }
        self
    }

    /// Replace the addresses of one role (the first one wins on failover).
    pub fn set(&mut self, role: ServiceRole, addresses: &[&str]) -> &mut Self {
        let mut kept: Vec<String> = Vec::new();
        for address in addresses {
            let address = address.trim();
            if !address.is_empty() && !kept.iter().any(|known| known == address) {
                kept.push(address.to_string());
            }
        }
        match self.roles.iter_mut().find(|entry| entry.role == role) {
            Some(entry) => entry.addresses = kept,
            None => self.roles.push(RoleReplicas {
                role,
                addresses: kept,
            }),
        }
        self
    }

    /// Addresses of one role in failover order; empty when the role is absent.
    #[must_use]
    pub fn addresses(&self, role: ServiceRole) -> &[String] {
        match self.roles.iter().find(|entry| entry.role == role) {
            Some(entry) => entry.addresses.as_slice(),
            None => &[],
        }
    }

    /// How many replicas a role has.
    #[must_use]
    pub fn replica_count(&self, role: ServiceRole) -> usize {
        self.addresses(role).len()
    }

    /// `true` when at least one role is served by more than one address.
    #[must_use]
    pub fn is_ha(&self) -> bool {
        self.roles.iter().any(|entry| entry.addresses.len() > 1)
    }
}

#[cfg(test)]
#[path = "edge_ha_tests.rs"]
mod tests;
