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
