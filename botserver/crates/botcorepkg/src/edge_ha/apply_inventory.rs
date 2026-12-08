//! The operator's replica inventory: `conf/edge-replicas.json` (#3164).
//!
//! The HA renderers take a [`ReplicaSet`], a [`CaddyHa`] policy and a [`MeetHa`]
//! coordination stanza as arguments so nothing in them reads a process
//! environment. This module is where those three inputs come from: a file in the
//! stack, next to `conf/topology.json` (#3245), that an operator writes.
//!
//! No file means "one replica per role", which is the single-replica install the
//! shipped writers already produce; the apply path then does nothing. Anything
//! the file declares that this build cannot understand — an unknown role, a
//! replica that is not an address, a misspelled key — is refused instead of
//! silently dropped, because a guessed replica list is a wrong edge.

use std::collections::BTreeMap;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::infra_defaults::{InfraDefaults, ServiceRole};
use crate::proxy_config::CONF_DIR;

use super::EdgeApplyError;
use super::{CaddyHa, MeetHa, ReplicaSet};

/// Name of the operator's replica inventory inside `conf/`.
pub const EDGE_INVENTORY_FILE: &str = "edge-replicas.json";

/// `<stack>/conf/edge-replicas.json` — the file that declares a replica set.
#[must_use]
pub fn inventory_path(stack: &Path) -> PathBuf {
    stack.join(CONF_DIR).join(EDGE_INVENTORY_FILE)
}

/// The replica inventory a stack declares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EdgeInventory {
    replicas: ReplicaSet,
    caddy: CaddyHa,
    meet: MeetHa,
}

impl EdgeInventory {
    /// Read `<stack>/conf/edge-replicas.json`. `Ok(None)` means the stack
    /// declares nothing and the single-replica writers keep the files.
    pub fn from_stack(stack: &Path) -> Result<Option<Self>, EdgeApplyError> {
        let path = inventory_path(stack);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => {
                return Err(EdgeApplyError::Inventory {
                    source: path.display().to_string(),
                    detail: format!("cannot be read: {error}"),
                })
            }
        };
        let defaults = InfraDefaults::from_stack(stack);
        Self::from_json(&text, &defaults, &path.display().to_string()).map(Some)
    }

    /// Parse an inventory document. Pure, so a test needs no filesystem.
    ///
    /// A `roles.<label>` entry is the **whole** address list of that role: it
    /// replaces the shipped single address, so every node that reads the same
    /// file renders the same bytes and a role can never silently keep an
    /// address the operator removed.
    pub fn from_json(
        text: &str,
        defaults: &InfraDefaults,
        source: &str,
    ) -> Result<Self, EdgeApplyError> {
        let declared: DeclaredInventory =
            serde_json::from_str(text).map_err(|error| EdgeApplyError::Inventory {
                source: source.to_string(),
                detail: format!("is not the expected document: {error}"),
            })?;

        if let Some(field) = declared.caddy.first_zero_field() {
            return Err(EdgeApplyError::Inventory {
                source: source.to_string(),
                detail: format!("caddy.{field} must be greater than zero"),
            });
        }

        let mut replicas = ReplicaSet::from_defaults(defaults);
        for (name, addresses) in &declared.roles {
            let role = role_for(name).ok_or_else(|| EdgeApplyError::Inventory {
                source: source.to_string(),
                detail: format!(
                    "'{name}' is not a service role; use one of: {}",
                    ServiceRole::ALL
                        .iter()
                        .map(|role| role.label())
                        .collect::<Vec<&str>>()
                        .join(", ")
                ),
            })?;
            if addresses.is_empty() {
                return Err(EdgeApplyError::Inventory {
                    source: source.to_string(),
                    detail: format!("role '{name}' declares no replica address"),
                });
            }
            let mut kept: Vec<&str> = Vec::new();
            for address in addresses {
                if address.parse::<IpAddr>().is_err() {
                    return Err(EdgeApplyError::Inventory {
                        source: source.to_string(),
                        detail: format!("replica '{address}' of role '{name}' is not an address"),
                    });
                }
                kept.push(address.as_str());
            }
            replicas.set(role, &kept);
        }

        Ok(Self {
            replicas,
            caddy: declared.caddy.into_policy(),
            meet: declared.meet.into_policy(),
        })
    }

    /// Addresses per role; the first one wins on failover.
    #[must_use]
    pub fn replicas(&self) -> &ReplicaSet {
        &self.replicas
    }

    /// Timeouts, limits and certificate storage of the rendered proxy.
    #[must_use]
    pub fn caddy(&self) -> &CaddyHa {
        &self.caddy
    }

    /// Coordination of the media cluster (empty `redis_address` = single node).
    #[must_use]
    pub fn meet(&self) -> &MeetHa {
        &self.meet
    }
}

/// The role a `roles` key names, by its DNS label (`system`, `chat`, …).
fn role_for(name: &str) -> Option<ServiceRole> {
    let name = name.trim();
    ServiceRole::ALL
        .into_iter()
        .find(|role| role.label().eq_ignore_ascii_case(name))
}

/// `conf/edge-replicas.json` as the operator writes it. Every field is optional:
/// a document with only `roles` keeps the shipped proxy and media policies, and
/// an unknown key is a typo that must not be silently ignored.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct DeclaredInventory {
    #[serde(default)]
    roles: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    caddy: DeclaredCaddy,
    #[serde(default)]
    meet: DeclaredMeet,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct DeclaredCaddy {
    admin_allow: Option<Vec<String>>,
    shared_storage_root: Option<String>,
    max_body_mb: Option<u64>,
    try_duration_secs: Option<u64>,
    try_interval_ms: Option<u64>,
    health_interval_secs: Option<u64>,
    health_timeout_secs: Option<u64>,
    fail_duration_secs: Option<u64>,
    max_fails: Option<u32>,
    dial_timeout_secs: Option<u64>,
    response_header_timeout_secs: Option<u64>,
    keepalive_secs: Option<u64>,
    grace_period_secs: Option<u64>,
}

impl DeclaredCaddy {
    /// Zero disables the retry/health/timeout policy in the generated
    /// Caddyfile. Refuse it at the inventory boundary instead of silently
    /// producing an edge that cannot fail over or detect a dead replica.
    fn first_zero_field(&self) -> Option<&'static str> {
        [
            ("max_body_mb", self.max_body_mb == Some(0)),
            ("try_duration_secs", self.try_duration_secs == Some(0)),
            ("try_interval_ms", self.try_interval_ms == Some(0)),
            ("health_interval_secs", self.health_interval_secs == Some(0)),
            ("health_timeout_secs", self.health_timeout_secs == Some(0)),
            ("fail_duration_secs", self.fail_duration_secs == Some(0)),
            ("max_fails", self.max_fails == Some(0)),
            ("dial_timeout_secs", self.dial_timeout_secs == Some(0)),
            (
                "response_header_timeout_secs",
                self.response_header_timeout_secs == Some(0),
            ),
            ("keepalive_secs", self.keepalive_secs == Some(0)),
            ("grace_period_secs", self.grace_period_secs == Some(0)),
        ]
        .into_iter()
        .find_map(|(field, is_zero)| is_zero.then_some(field))
    }

    /// The shipped policy with the declared fields replaced.
    fn into_policy(self) -> CaddyHa {
        let shipped = CaddyHa::default();
        CaddyHa {
            admin_allow: self.admin_allow.unwrap_or(shipped.admin_allow),
            shared_storage_root: self.shared_storage_root.or(shipped.shared_storage_root),
            max_body_mb: self.max_body_mb.unwrap_or(shipped.max_body_mb),
            try_duration_secs: self.try_duration_secs.unwrap_or(shipped.try_duration_secs),
            try_interval_ms: self.try_interval_ms.unwrap_or(shipped.try_interval_ms),
            health_interval_secs: self
                .health_interval_secs
                .unwrap_or(shipped.health_interval_secs),
            health_timeout_secs: self.health_timeout_secs.unwrap_or(shipped.health_timeout_secs),
            fail_duration_secs: self.fail_duration_secs.unwrap_or(shipped.fail_duration_secs),
            max_fails: self.max_fails.unwrap_or(shipped.max_fails),
            dial_timeout_secs: self.dial_timeout_secs.unwrap_or(shipped.dial_timeout_secs),
            response_header_timeout_secs: self
                .response_header_timeout_secs
                .unwrap_or(shipped.response_header_timeout_secs),
            keepalive_secs: self.keepalive_secs.unwrap_or(shipped.keepalive_secs),
            grace_period_secs: self.grace_period_secs.unwrap_or(shipped.grace_period_secs),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct DeclaredMeet {
    redis_address: Option<String>,
    redis_db: Option<u16>,
    region: Option<String>,
}

impl DeclaredMeet {
    fn into_policy(self) -> MeetHa {
        MeetHa {
            redis_address: self
                .redis_address
                .map(|address| address.trim().to_string())
                .filter(|address| !address.is_empty()),
            redis_db: self.redis_db.unwrap_or(0),
            region: self.region.filter(|region| !region.trim().is_empty()),
        }
    }
}
