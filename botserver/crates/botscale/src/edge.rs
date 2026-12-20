//! Caddy edge route planning for multi-machine installations (#4571).

use std::collections::BTreeSet;

use botcontracts::cluster::{MachineRecord, MachineState};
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
    pub fn active_upstreams<'a>(&self, group: &'a [EdgeReplica], required_role: ExecutionRole) -> Vec<&'a EdgeReplica> {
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

    /// Build an edge topology from the machines registered in Cloud →
    /// Infrastructure. Only healthy/draining machines with active assignments
    /// contribute upstreams; stale, revoked and wrong-version machines are
    /// excluded so they never receive new traffic.
    #[must_use]
    pub fn from_machines(
        machines: &[MachineRecord],
        required_version: &str,
        now_ms: i64,
        heartbeat_ttl_ms: i64,
    ) -> Self {
        let mut topology = Self {
            suite_hosts: Vec::new(),
            cloud_hosts: Vec::new(),
            login_hosts: Vec::new(),
            api_hosts: Vec::new(),
            worker_hosts: Vec::new(),
            vibe_hosts: Vec::new(),
            sticky_sessions: false,
        };
        for machine in machines {
            let effective = machine.effective_state(now_ms, heartbeat_ttl_ms, required_version);
            if !matches!(effective, MachineState::Ready | MachineState::Draining) {
                continue;
            }
            let roles: Vec<ExecutionRole> = machine
                .roles
                .iter()
                .filter(|assignment| {
                    assignment.desired_replicas > 0
                        && assignment.state != MachineState::Revoked
                })
                .map(|assignment| assignment.role)
                .collect();
            if roles.is_empty() {
                continue;
            }
            let replica = EdgeReplica {
                replica_id: machine.machine_id.clone(),
                address: machine.address.clone(),
                roles: roles.clone(),
                draining: machine.drain || effective == MachineState::Draining,
            };
            if roles.contains(&ExecutionRole::Gateway) {
                topology.suite_hosts.push(replica.clone());
                topology.cloud_hosts.push(replica.clone());
                topology.login_hosts.push(replica.clone());
                topology.api_hosts.push(replica.clone());
            }
            if roles.contains(&ExecutionRole::Realtime) && !roles.contains(&ExecutionRole::Gateway) {
                topology.api_hosts.push(replica.clone());
            }
            if roles.contains(&ExecutionRole::Vibe) || roles.contains(&ExecutionRole::VibeHost) {
                topology.vibe_hosts.push(replica.clone());
            }
            if roles.iter().any(|role| {
                !matches!(
                    role,
                    ExecutionRole::Gateway | ExecutionRole::Realtime
                )
            }) {
                topology.worker_hosts.push(replica);
            }
        }
        topology
    }
}

/// Render a deployable, drain-aware Caddyfile for the scale role topology.
///
/// `domain` is the tenant/platform domain; sites are `suite.`, `cloud.`,
/// `login.`, `chat.` and `api.` under it. The chat host splits API/WebSocket
/// traffic to gateway/realtime replicas and UI traffic to the suite surface.
/// `lb_policy round_robin` avoids sticky sessions; active probes hit the
/// readiness endpoints so draining replicas leave rotation while liveness
/// (`/health`) remains available.
pub fn render_scale_caddyfile(topology: &EdgeTopology, domain: &str) -> Result<String, String> {
    topology.validate()?;
    let domain = domain.trim().trim_end_matches('.').to_ascii_lowercase();
    if domain.is_empty()
        || !domain
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '.' || ch == '-')
    {
        return Err("invalid edge domain".to_string());
    }
    let gateway = topology.active_upstreams(&topology.api_hosts, ExecutionRole::Gateway);
    let realtime = topology.active_upstreams(&topology.api_hosts, ExecutionRole::Realtime);
    if gateway.is_empty() {
        return Err("at least one healthy gateway upstream is required".to_string());
    }
    if realtime.is_empty() {
        return Err("at least one healthy realtime upstream is required".to_string());
    }
    let suite = topology.active_upstreams(&topology.suite_hosts, ExecutionRole::Gateway);
    let cloud = topology.active_upstreams(&topology.cloud_hosts, ExecutionRole::Gateway);
    let login = topology.active_upstreams(&topology.login_hosts, ExecutionRole::Gateway);
    if suite.is_empty() || cloud.is_empty() || login.is_empty() {
        return Err("suite, cloud and login surfaces need an active gateway replica".to_string());
    }
    let endpoint = |replica: &EdgeReplica, port: u16| -> String {
        let address = replica.address.trim();
        if address.contains(':') {
            address.to_string()
        } else {
            format!("{address}:{port}")
        }
    };
    let pool = |replicas: &[&EdgeReplica], port: u16| -> String {
        replicas
            .iter()
            .map(|replica| endpoint(replica, port))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let mut botserver_endpoints: Vec<String> = gateway
        .iter()
        .map(|replica| endpoint(replica, 8080))
        .collect();
    for replica in &realtime {
        let address = endpoint(replica, 8080);
        if !botserver_endpoints.contains(&address) {
            botserver_endpoints.push(address);
        }
    }
    let botserver_pool = botserver_endpoints.join(" ");
    let mut out = String::new();
    out.push_str("{\n\tadmin off\n\tgrace_period 10s\n}\n\n");
    out.push_str("# Generated from Cloud Infrastructure scale topology (#4563/#4571).\n");
    out.push_str("# No sticky sessions; active probes use drain-aware readiness endpoints.\n\n");
    out.push_str("(common) {\n\tencode zstd gzip\n\theader {\n");
    out.push_str("\t\tStrict-Transport-Security \"max-age=63072000; includeSubDomains\"\n");
    out.push_str("\t\tX-Content-Type-Options \"nosniff\"\n\t\tX-Frame-Options \"SAMEORIGIN\"\n");
    out.push_str("\t\tReferrer-Policy \"strict-origin-when-cross-origin\"\n\t\t-Server\n\t}\n}\n\n");
    let render_proxy = |out: &mut String,
                        upstreams: &str,
                        health: &str,
                        indent: &str| {
        let inner = format!("{indent}\t");
        out.push_str(&format!("{indent}reverse_proxy {upstreams} {{\n"));
        out.push_str(&format!("{inner}lb_policy round_robin\n"));
        out.push_str(&format!("{inner}lb_try_duration 5s\n"));
        out.push_str(&format!("{inner}lb_try_interval 250ms\n"));
        out.push_str(&format!("{inner}health_uri {health}\n"));
        out.push_str(&format!("{inner}health_interval 5s\n"));
        out.push_str(&format!("{inner}health_timeout 2s\n"));
        out.push_str(&format!("{inner}health_status 2xx\n"));
        out.push_str(&format!("{inner}max_fails 2\n"));
        out.push_str(&format!("{inner}fail_duration 30s\n"));
        out.push_str(&format!("{inner}unhealthy_status 500 502 503 504\n"));
        out.push_str(&format!("{inner}flush_interval -1\n"));
        out.push_str(&format!("{inner}transport http {{\n"));
        out.push_str(&format!("{inner}\tdial_timeout 2s\n"));
        out.push_str(&format!("{inner}\tresponse_header_timeout 10s\n"));
        out.push_str(&format!("{inner}\tkeepalive 30s\n"));
        out.push_str(&format!("{inner}}}\n{indent}}}\n"));
    };
    let login_site = format!("login.{domain}");
    for (label, replicas, port, health) in [
        ("suite", suite.as_slice(), 3000_u16, "/ready"),
        ("cloud", cloud.as_slice(), 4000_u16, "/ready"),
        ("login", login.as_slice(), 5000_u16, "/ready"),
    ] {
        out.push_str(&format!("{label}.{domain} {{\n"));
        out.push_str("\timport common\n\trequest_body {\n\t\tmax_size 25MB\n\t}\n");
        if label != "login" {
            out.push_str("\t@edge_ha_auth_paths path /login /login/* /signup /signup/*\n");
            out.push_str(&format!(
                "\tredir @edge_ha_auth_paths https://{login_site}{{uri}} 308\n"
            ));
        }
        render_proxy(&mut out, &pool(replicas, port), health, "\t");
        out.push_str("}\n\n");
    }
    out.push_str(&format!("chat.{domain} {{\n"));
    out.push_str("\timport common\n\trequest_body {\n\t\tmax_size 25MB\n\t}\n");
    out.push_str("\t@edge_ha_auth_paths path /login /login/* /signup /signup/*\n");
    out.push_str(&format!(
        "\tredir @edge_ha_auth_paths https://{login_site}{{uri}} 308\n"
    ));
    out.push_str("\t# botserver: the API, the WebSocket, and the two paths a monitor probes.\n");
    out.push_str("\t@gb_chat_botserver path /api/* /ws /ws/* /ready /health\n");
    out.push_str("\thandle @gb_chat_botserver {\n");
    render_proxy(
        &mut out,
        &botserver_pool,
        "/api/scale/edge/ready",
        "\t\t",
    );
    out.push_str("\t}\n\t# the suite UI: pages, assets, the chat shell.\n");
    out.push_str("\thandle {\n");
    render_proxy(&mut out, &pool(suite.as_slice(), 3000), "/ready", "\t\t");
    out.push_str("\t}\n}\n\n");
    out.push_str(&format!("api.{domain} {{\n"));
    out.push_str("\timport common\n\trequest_body {\n\t\tmax_size 25MB\n\t}\n");
    out.push_str("\t@edge_ha_auth_paths path /login /login/* /signup /signup/*\n");
    out.push_str(&format!(
        "\tredir @edge_ha_auth_paths https://{login_site}{{uri}} 308\n"
    ));
    render_proxy(
        &mut out,
        &pool(gateway.as_slice(), 8080),
        "/api/scale/edge/ready",
        "\t",
    );
    out.push_str("}\n");
    Ok(out)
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

    #[test]
    fn caddy_render_splits_surfaces_and_skips_draining_replicas() {
        let topology = EdgeTopology {
            suite_hosts: vec![
                replica("gb-01", "gb-01.example", vec![ExecutionRole::Gateway, ExecutionRole::Realtime], false),
                replica("gb-02", "gb-02.example", vec![ExecutionRole::Gateway, ExecutionRole::Realtime], true),
            ],
            cloud_hosts: vec![replica("gb-01", "gb-01.example", vec![ExecutionRole::Gateway], false)],
            login_hosts: vec![replica("gb-01", "gb-01.example", vec![ExecutionRole::Gateway], false)],
            api_hosts: vec![
                replica("gb-01", "gb-01.example", vec![ExecutionRole::Gateway, ExecutionRole::Realtime], false),
                replica("gb-02", "gb-02.example", vec![ExecutionRole::Gateway, ExecutionRole::Realtime], true),
            ],
            worker_hosts: vec![],
            vibe_hosts: vec![],
            sticky_sessions: false,
        };
        let caddy = render_scale_caddyfile(&topology, "cluster.example")
            .unwrap_or_else(|error| panic!("render failed: {error}"));
        assert!(caddy.contains("suite.cluster.example {"));
        assert!(caddy.contains("chat.cluster.example {"));
        assert!(caddy.contains("lb_policy round_robin"));
        assert!(caddy.contains("/api/scale/edge/ready"));
        assert!(caddy.contains("gb-01.example:8080"));
        assert!(!caddy.contains("gb-02.example"));
        assert!(!caddy.contains("lb_policy cookie"));
    }

    #[test]
    fn topology_from_machines_excludes_stale_and_revoked() {
        let machine = |id: &str, state: botcontracts::cluster::MachineState, last: i64| {
            botcontracts::cluster::MachineRecord {
                machine_id: id.to_string(),
                organization_id: "org-1".to_string(),
                name: id.to_string(),
                state,
                address: format!("{id}.example"),
                software_version: "7.1.3".to_string(),
                capabilities: vec![],
                labels: vec![],
                cpu_millicores: 1_000,
                memory_mb: 1_024,
                disk_mb: 10_000,
                roles: vec![botcontracts::cluster::ServiceAssignment {
                    role: ExecutionRole::Gateway,
                    desired_replicas: 1,
                    observed_replicas: 1,
                    state: botcontracts::cluster::MachineState::Ready,
                }],
                last_heartbeat_ms: last,
                enrollment_generation: 1,
                drain: false,
            }
        };
        let machines = vec![
            machine("gb-01", botcontracts::cluster::MachineState::Ready, 1_000),
            machine("gb-02", botcontracts::cluster::MachineState::Ready, 0),
            machine("gb-03", botcontracts::cluster::MachineState::Revoked, 1_000),
        ];
        let topology = EdgeTopology::from_machines(&machines, "7.1.3", 1_100, 500);
        assert_eq!(topology.api_hosts.len(), 1);
        assert_eq!(topology.api_hosts[0].replica_id, "gb-01");
    }
}
