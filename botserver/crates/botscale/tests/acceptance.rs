//! Executable acceptance checks for scale coordination using the local
//! reference adapters. These mirror the multi-replica/multi-host semantics
//! without requiring PostgreSQL or a live network, and are also covered by the
//! PostgreSQL adapters through the same contracts.

use botcontracts::cluster::{ActorKind, ClusterActor};
use botcontracts::events::{ReplayRequest, StreamKey, EVENT_SCHEMA_VERSION};
use botcontracts::placement::{HostRecord, HostState, WorkloadId};
use botcontracts::roles::ExecutionRole;
use botcontracts::run::{DurableRun, RunState};
use botscale::cluster::ClusterManager;
use botscale::outbox::OutboxLog;
use botscale::placement::PlacementStore;
use botscale::runs::RunCoordinator;
use serde_json::json;

fn host(id: &str, now_ms: i64) -> HostRecord {
    HostRecord {
        host_id: id.to_string(),
        address: format!("{id}.internal"),
        state: HostState::Ready,
        cpu_millicores_total: 8_000,
        cpu_millicores_used: 0,
        memory_mb_total: 16_384,
        memory_mb_used: 0,
        disk_mb_total: 200_000,
        disk_mb_used: 0,
        active_vms: 0,
        max_vms: 64,
        labels: vec!["incus".to_string()],
        version: "7.1.3".to_string(),
        last_heartbeat_ms: now_ms,
        reserved_headroom_percent: 10,
    }
}

#[test]
fn two_replicas_recover_expired_relay_claim_and_replay_durable_stream() {
    let log = OutboxLog::new();
    let event = log
        .append(
            "tenant-a",
            "thread-1",
            "chat.done",
            EVENT_SCHEMA_VERSION,
            json!({"seq": 1, "text": "done"}),
            1_000,
            None,
            None,
            Some("idem-1".to_string()),
        )
        .unwrap_or_else(|error| panic!("append failed: {error}"));
    let duplicate = log
        .append(
            "tenant-a",
            "thread-1",
            "chat.done",
            EVENT_SCHEMA_VERSION,
            json!({"seq": 1, "text": "done"}),
            1_000,
            None,
            None,
            Some("idem-1".to_string()),
        )
        .unwrap_or_else(|error| panic!("idempotent append failed: {error}"));
    assert_eq!(duplicate.sequence, event.sequence);
    assert_eq!(duplicate.event_id, event.event_id);

    let relay_a = log.claim_batch("replica-a", 10, 2_000, 500);
    assert_eq!(relay_a.len(), 1);
    let relay_b_early = log.claim_batch("replica-b", 10, 2_200, 500);
    assert!(relay_b_early.is_empty());
    let relay_b_recovered = log.claim_batch("replica-b", 10, 2_501, 500);
    assert_eq!(relay_b_recovered.len(), 1);
    assert!(log.acknowledge(&event.event_id));

    let page = log
        .replay(
            true,
            &ReplayRequest {
                stream: StreamKey::new("tenant-a", "thread-1"),
                after_sequence: 0,
                limit: 10,
            },
            100,
        )
        .unwrap_or_else(|error| panic!("replay failed: {error}"));
    assert_eq!(page.events.len(), 1);
    assert_eq!(page.next_sequence, event.sequence);
    assert!(!page.has_more);
    assert!(log
        .replay(
            false,
            &ReplayRequest {
                stream: StreamKey::new("tenant-a", "thread-1"),
                after_sequence: 0,
                limit: 10,
            },
            100,
        )
        .is_err());
}

#[test]
fn two_host_failover_moves_workload_and_fences_old_host_generation() {
    let store = PlacementStore::new(5_000);
    store
        .register_host(host("host-a", 1_000))
        .unwrap_or_else(|error| panic!("register a: {error}"));
    store
        .register_host(host("host-b", 1_000))
        .unwrap_or_else(|error| panic!("register b: {error}"));
    let workload = WorkloadId::project("project-1", "production");
    let placed = store
        .place(
            workload.clone(),
            Some("host-a"),
            &["incus".to_string()],
            "gbdrive://workspaces/project-1",
            "image-1",
            1_000,
        )
        .unwrap_or_else(|error| panic!("place failed: {error}"));
    assert_eq!(placed.host_id, "host-a");
    let moved = store
        .move_workload(&workload, "host-b", 2_000, 10_000)
        .unwrap_or_else(|error| panic!("move failed: {error}"));
    assert_eq!(moved.host_id, "host-b");
    assert_eq!(moved.placement_generation, placed.generation + 1);
    assert!(store
        .authorize_command(&workload, "host-a", placed.generation, 2_100)
        .is_err());
    assert!(store
        .authorize_command(&workload, "host-b", moved.placement_generation, 2_100)
        .is_ok());
    assert!(store
        .authorize_command(
            &workload,
            "host-b",
            moved.placement_generation,
            moved.lease_expiration_ms + 1,
        )
        .is_err());
}

#[test]
fn cloud_admin_enrollment_assignment_and_drain_are_audited_and_tenant_scoped() {
    let manager = ClusterManager::new("7.1.3", 5_000);
    let admin = ClusterActor {
        actor_id: "admin-1".to_string(),
        tenant_id: "org-1".to_string(),
        kind: ActorKind::OrganizationAdmin,
    };
    let other = ClusterActor {
        actor_id: "admin-2".to_string(),
        tenant_id: "org-2".to_string(),
        kind: ActorKind::OrganizationAdmin,
    };
    manager
        .issue_enrollment_token(&admin, "token-1", "org-1", 10_000)
        .unwrap_or_else(|error| panic!("token failed: {error}"));
    assert!(manager
        .issue_enrollment_token(&admin, "token-2", "org-2", 10_000)
        .is_err());
    let machine = manager
        .enroll_machine(
            "token-1",
            "machine-1",
            "org-1",
            "GB-01",
            "gb-01.internal",
            "7.1.3",
            vec!["incus".to_string()],
            vec!["office".to_string()],
            4_000,
            8_192,
            100_000,
            1_000,
        )
        .unwrap_or_else(|error| panic!("enroll failed: {error}"));
    assert_eq!(machine.enrollment_generation, 1);
    assert!(manager
        .enroll_machine(
            "token-1",
            "machine-2",
            "org-1",
            "GB-02",
            "gb-02.internal",
            "7.1.3",
            vec![],
            vec![],
            4_000,
            8_192,
            100_000,
            1_001,
        )
        .is_err());
    let preview = manager
        .apply_assignment(&admin, "machine-1", ExecutionRole::Office, 2, 1, 1_000)
        .unwrap_or_else(|error| panic!("assignment failed: {error}"));
    assert!(preview.minimum_capacity_ok);
    assert!(manager
        .apply_assignment(&other, "machine-1", ExecutionRole::Office, 2, 2, 1_000)
        .is_err());
    manager
        .set_drain(&admin, "machine-1", true, 1_100)
        .unwrap_or_else(|error| panic!("drain failed: {error}"));
    let summary = manager.summary(1_100, 3, 50);
    assert_eq!(summary.machines_total, 1);
    assert_eq!(summary.machines_ready, 0);
    assert_eq!(summary.draining, 1);
    assert_eq!(summary.queued_jobs, 3);
    assert!(manager.audits().iter().any(|entry| entry.action == "machine.drain"));
}

#[test]
fn interrupted_non_idempotent_run_becomes_outcome_unknown_without_blind_retry() {
    let coordinator = RunCoordinator::new();
    coordinator
        .register_run(DurableRun {
            run_id: "run-1".to_string(),
            tenant_id: "org-1".to_string(),
            project_id: "project-1".to_string(),
            environment: "production".to_string(),
            state: RunState::Pending,
            executor_owner: None,
            executor_generation: 0,
            idempotency_key: "run-1".to_string(),
            last_sequence: 0,
            outcome: None,
            updated_at_ms: 1_000,
        })
        .unwrap_or_else(|error| panic!("register failed: {error}"));
    coordinator
        .assign_executor("run-1", "host-a", 1, 1_000)
        .unwrap_or_else(|error| panic!("assign failed: {error}"));
    let recovered = coordinator
        .recover_host_loss("run-1", "host-a", 1, Some("host-b"), 2, true, 2_000)
        .unwrap_or_else(|error| panic!("recover failed: {error}"));
    assert_eq!(recovered.state, RunState::OutcomeUnknown);
    assert_eq!(recovered.executor_owner, None);
    assert!(recovered.outcome.is_some());
}
