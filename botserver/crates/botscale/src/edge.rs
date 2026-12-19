//! Caddy edge route planning for multi-machine installations (#4571).

use std::collections::BTreeSet;

use botcontracts::roles::ExecutionRole;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EdgeReplica {
    pub replica_id: String,
    pub address: String,
    pub roles: Vec<ExecutionRole>,
    pub draining: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EdgeTopology {
    pub suite_hosts: Vec<EdgeReplica>,
    pub cloud_hosts: Vec<EdgeReplica>,
    pub login_hosts: Vec<EdgeReplica>,
    pub api_hosts: Vec<EdgeReplica>,
    pub worker_hosts: Vec<EdgeReplica>,
    pub vibe_hosts: Vec<EdgeReplica>,
    pub sticky_sessions: bool,
}

impl EdgeTopology {
    pub fn validate(&self) -> Result<(), String> {
        if self.sticky_sessions {
            return Err("sticky sessions are not supported for HA routing".to_string());
        }
        let mut addresses = BTreeSet::new();
        for group in [
            &self.suite_hosts,
            &self.cloud_hosts,
            &self.login_hosts,
            &self.api_hosts,
            &self.worker_hosts,
            &self.vibe_hosts,
        ] {
            for replica in group {
                if replica.replica_id.trim().is_empty() || replica.address.trim().is_empty() {
                    return Err("replica id and symbolic address are required".to_string());
                }
                if replica.address.starts_with("10.")
                    || replica.address.starts_with("192.168.")
                    || replica.address.starts_with("172.16.")
                {
                    return Err("use symbolic/reserved addresses in committed topology".to_string());
                }
                if !addresses.insert(format!("{}:{}", replica.replica_id, replica.address)) {
                    return Err(format!("duplicate replica {}", replica.replica_id));
                }
            }
        }
        if !self.api_hosts
            .iter()
            .any(|replica| replica.roles.contains(&ExecutionRole::Gateway) && !replica.draining)
        {
            return Err("at least one healthy gateway replica is required".to_string());
        }
        Ok(())
    }

    /// Active upstreams exclude draining and non-serving role replicas. A
    /// draining node stops receiving new traffic while its /health is alive.
    #[must_use]
    pub fn active_upstreams(&self, group: &[EdgeReplica], required_role: ExecutionRole) -> Vec<&EdgeReplica> {
        group
            .iter()
            .filter(|replica| !replica.draining && replica.roles.contains(&required_role))
            .collect()
    }

    #[must_use]
    pub fn routes(&self) -> Result<Vec<String>, String> {
        self.validate()?;
        let mut routes = Vec::new();
        for (surface, hosts, role) in [
            ("suite", &self.suite_hosts, ExecutionRole::Gateway),
            ("cloud", &self.cloud_hosts, ExecutionRole::Gateway),
            ("login", &self.login_hosts, ExecutionRole::Gateway),
            ("api", &self.api_hosts, ExecutionRole::Gateway),
            ("ws", &self.api_hosts, ExecutionRole::Realtime),
        ] {
            let upstreams = self.active_upstreams(hosts, role);
            if upstreams.is_empty() && (surface == "api" || surface == "ws") {
                return Err(format!("no active upstream for {surface}"));
            }
            routes.push(format!(
                "{surface} -> {}",
                upstreams
                    .iter()
                    .map(|replica| replica.address.as_str())
                    .collect::<Vec<_>>()
                    .join(",")
            ));
        }
        routes.push("health -> liveness (public, never drain-aware)".to_string());
        routes.push("ready -> authenticated private probe (drain-aware)".to_string());
        Ok(routes)
    }

    /// Deterministic model of whether the edge forwards new traffic. Liveness
    /// remains true during drain; readiness is false.
    #[must_use]
    pub fn readiness_decision(&self, replica: &EdgeReplica, dependencies_ok: bool) -> (bool, bool) {
        let liveness = true;
        let ready = dependencies_ok
            && !replica.draining
            && !replica.roles.is_empty();
        (liveness, ready)
    }

    /// Validate that at least one active replica remains after losing any one
    /// machine, or report the single-node dependency.
    #[must_use]
    pub fn failover_headroom(&self) -> bool {
        self.active_upstreams(&self.api_hosts, ExecutionRole::Gateway).len() >= 2
            && self.active_upstreams(&self.api_hosts, ExecutionRole::Realtime).len() >= 2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn replica(id: &str, address: &str, roles: Vec<ExecutionRole>, draining: bool) -> EdgeReplica {
        EdgeReplica {
            replica_id: id.to_string(),
            address: address.to_string(),
            roles,
            draining,
        }
    }

    #[test]
    fn routes_skip_draining_replicas_and_keep_liveness_separate() {
        let topology = EdgeTopology {
            suite_hosts: vec![],
            cloud_hosts: vec![],
            login_hosts: vec![],
            api_hosts: vec![
                replica("gb-01", "gb-01.example", vec![ExecutionRole::Gateway, ExecutionRole::Realtime], false),
                replica("gb-02", "gb-02.example", vec![ExecutionRole::Gateway, ExecutionRole::Realtime], true),
            ],
            worker_hosts: vec![],
            vibe_hosts: vec![],
            sticky_sessions: false,
        };
        let routes = topology.routes().unwrap_or_else(|e| panic!("{e}"));
        let api_route = routes
            .iter()
            .find(|route| route.starts_with("api ->"))
            .cloned()
            .unwrap_or_default();
        assert!(api_route.contains("gb-01.example"));
        assert!(!api_route.contains("gb-02.example"));
        let (live, ready) = topology.readiness_decision(&topology.api_hosts[1], true);
        assert!(live);
        assert!(!ready);
        assert!(!topology.failover_headroom());
    }

    #[test]
    fn rejects_sticky_sessions_and_real_internal_ips() {
        let mut topology = EdgeTopology {
            suite_hosts: vec![],
            cloud_hosts: vec![],
            login_hosts: vec![],
            api_hosts: vec![replica(
                "gb-01",
                "10.0.0.5",
                vec![ExecutionRole::Gateway],
                false,
            )],
            worker_hosts: vec![],
            vibe_hosts: vec![],
            sticky_sessions: false,
        };
        assert!(topology.validate().is_err());
        topology.api_hosts[0].address = "gb-01.example".to_string();
        topology.sticky_sessions = true;
        assert!(topology.validate().is_err());
    }
}
