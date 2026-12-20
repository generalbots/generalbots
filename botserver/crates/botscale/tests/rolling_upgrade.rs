//! Offline rolling-upgrade and edge-drain acceptance checks.

use botcontracts::jobs::{JobRecord, JobState};
use botcontracts::roles::ExecutionRole;
use botscale::edge::{EdgeReplica, EdgeTopology};
use botscale::scheduler::SchedulerStore;

fn replica(
    id: &str,
    address: &str,
    roles: Vec<ExecutionRole>,
    draining: bool,
) -> EdgeReplica {
    EdgeReplica {
        replica_id: id.to_string(),
        address: address.to_string(),
        roles,
        draining,
    }
}

#[test]
fn rolling_upgrade_drains_new_claims_and_fences_stale_completion() {
    let scheduler = SchedulerStore::new();
    let job = JobRecord::queued("job-1", "tenant-1", "office", "occ-1", "idem-1");
    let id = scheduler
        .enqueue(job)
        .unwrap_or_else(|error| panic!("enqueue failed: {error}"));
    assert_eq!(id, "job-1");
    let claimed = scheduler
        .claim("worker-a", "office", 1_000, 500)
        .unwrap_or_else(|error| panic!("claim failed: {error}"))
        .unwrap_or_else(|| panic!("expected worker-a to claim the due job"));
    assert_eq!(claimed.generation, 1);
    assert_eq!(claimed.state, JobState::Running);

    scheduler
        .renew("job-1", "worker-a", claimed.generation, 2_000)
        .unwrap_or_else(|error| panic!("renew failed: {error}"));
    scheduler.drain();
    assert!(scheduler
        .claim("worker-b", "office", 1_100, 500)
        .unwrap_or_else(|error| panic!("drain claim failed: {error}"))
        .is_none());
    assert!(scheduler
        .complete("job-1", "worker-b", claimed.generation, None, 1_200)
        .is_err());
    scheduler
        .complete(
            "job-1",
            "worker-a",
            claimed.generation,
            Some("gbdrive://converted/job-1".to_string()),
            1_200,
        )
        .unwrap_or_else(|error| panic!("fenced completion failed: {error}"));
    let stored = scheduler
        .job("job-1")
        .unwrap_or_else(|| panic!("completed job missing"));
    assert_eq!(stored.state, JobState::Completed);
    assert_eq!(
        stored.result_ref.as_deref(),
        Some("gbdrive://converted/job-1")
    );
    scheduler.resume();
    assert!(!scheduler.is_draining());
}

#[test]
fn edge_drain_stops_new_traffic_while_liveness_remains_true() {
    let mut topology = EdgeTopology {
        suite_hosts: vec![],
        cloud_hosts: vec![],
        login_hosts: vec![],
        api_hosts: vec![
            replica(
                "gb-01",
                "gb-01.example",
                vec![ExecutionRole::Gateway, ExecutionRole::Realtime],
                false,
            ),
            replica(
                "gb-02",
                "gb-02.example",
                vec![ExecutionRole::Gateway, ExecutionRole::Realtime],
                false,
            ),
        ],
        worker_hosts: vec![],
        vibe_hosts: vec![],
        sticky_sessions: false,
    };
    assert!(topology.failover_headroom());
    topology.api_hosts[1].draining = true;
    let routes = topology
        .routes()
        .unwrap_or_else(|error| panic!("routes failed: {error}"));
    let api_route = routes
        .iter()
        .find(|route| route.starts_with("api ->"))
        .cloned()
        .unwrap_or_default();
    assert!(api_route.contains("gb-01.example"));
    assert!(!api_route.contains("gb-02.example"));
    assert!(!topology.failover_headroom());
    let (live, ready) = topology.readiness_decision(&topology.api_hosts[1], true);
    assert!(live);
    assert!(!ready);
}
