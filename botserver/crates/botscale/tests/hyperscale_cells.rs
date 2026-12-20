//! Offline hyperscale cell/regional design checks (#4617).
//!
//! These tests cover the additive cell mode: directory routing, per-cell
//! partition isolation, connection-tier sizing for millions of connections,
//! sharded VM placement/fencing and the per-cell/region capacity model.

use botcontracts::capacity::{
    plan_cell_capacity, CapacityTier, CellCapacityRequest, CellNodeProfile, RegionalDemand,
};
use botcontracts::cell::{
    plan_connection_tier, ConnectionDemand, ConnectionTierSpec, DEFAULT_CELL_ID,
};
use botscale::capacity::simulate_cell_tier;
use botscale::connection_tier::ConnectionGateway;
use botscale::partitioned_outbox::PartitionedOutbox;
use botscale::sharded_placement::ShardedPlacementStore;
use serde_json::json;

#[test]
fn provider_scale_is_multiplied_per_cell_and_region_not_one_global_authority() {
    let request = CellCapacityRequest::preset(CapacityTier::ProviderScale);
    let plan = plan_cell_capacity(&request).unwrap_or_else(|error| panic!("{error}"));
    assert!(plan.cells_total >= plan.regions.len() as u64);
    assert_eq!(plan.totals.postgres_authorities, plan.cells_total);
    assert_eq!(plan.totals.redis_namespaces, plan.cells_total);
    assert_eq!(plan.totals.storage_prefixes, plan.cells_total);
    assert_eq!(
        plan.totals.total_nodes,
        plan.cells_total * u64::from(plan.cell.total_nodes_per_cell())
    );
    assert!(plan.totals.total_nodes > plan.cells_total);
    assert!(plan
        .notes
        .iter()
        .any(|note| note.contains("per-cell capacity model")));
    assert!(!plan.bottlenecks.is_empty());
}

#[test]
fn single_node_tier_preserves_local_cell_compatibility() {
    assert_eq!(DEFAULT_CELL_ID, "local");
    let plan = plan_cell_capacity(&CellCapacityRequest::preset(CapacityTier::SingleNode))
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(plan.cells_total, 1);
    assert_eq!(plan.regions.len(), 1);

    let custom = CellCapacityRequest {
        tier: CapacityTier::SingleCell,
        demand: RegionalDemand::single_cell(),
        cell: CellNodeProfile::single_cell_tier(),
    };
    let custom_plan = plan_cell_capacity(&custom).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(custom_plan.cells_total, 1);
}

#[test]
fn connection_tier_sizes_millions_with_bounded_memory_and_queues() {
    let spec = ConnectionTierSpec::provider_scale();
    let plan = plan_connection_tier(
        &ConnectionDemand {
            persistent_connections: 20_000_000,
            concurrent_operations: 5_000_000,
            active_tenants: 1_000_000,
        },
        &spec,
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert!(plan.nodes_total > plan.nodes_required);
    assert!(plan.total_connection_capacity >= 20_000_000);
    assert!(plan.total_operation_capacity >= 5_000_000);
    assert!(plan.bounded_memory_bytes > 0);
    assert_eq!(plan.per_client_queue_depth, spec.per_client_queue_depth);

    let gateway = ConnectionGateway::new("cell-a", &spec, 1_024);
    assert_eq!(gateway.cell_id(), "cell-a");
    assert!(gateway.bounded_memory_bytes(&spec) > 0);
}

#[test]
fn cell_partitions_isolate_noisy_tenant_and_support_cross_cell_audit_events() {
    let outbox = PartitionedOutbox::new("cell-a", 16);
    let noisy_partition = outbox.partition_for("noisy", "thread-noisy");
    let quiet_stream = "thread-2";
    let quiet_partition = outbox.partition_for("quiet", quiet_stream);
    assert_ne!(noisy_partition, quiet_partition);
    for index in 0..50 {
        outbox
            .append(
                "noisy",
                "thread-noisy",
                "chat.delta",
                1,
                json!({"n": index}),
                index as i64,
                None,
                None,
                Some(format!("noisy-{index}")),
            )
            .unwrap_or_else(|error| panic!("{error}"));
    }
    let quiet_event = outbox
        .append(
            "quiet",
            quiet_stream,
            "chat.done",
            1,
            json!({"ok": true}),
            100,
            None,
            None,
            Some("quiet-1".into()),
        )
        .unwrap_or_else(|error| panic!("{error}"));
    let quiet_batch = outbox
        .claim_partition_batch(quiet_event.partition_id, "relay-q", 8, 200, 1_000, 8)
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(quiet_batch.len(), 1);
    assert_eq!(quiet_event.partition_id, quiet_partition);
    let noisy_batch = outbox
        .claim_partition_batch(noisy_partition, "relay-n", 50, 200, 1_000, 4)
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(noisy_batch.len(), 4);
    let cross = outbox
        .append_cross_cell(
            "cell-b",
            "quiet",
            "integration.sync",
            json!({"record": 1}),
            300,
            "cross-1",
        )
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(cross.cell_id, "cell-a");
    assert!(outbox
        .append_cross_cell("cell-a", "quiet", "integration.sync", json!({}), 301, "cross-2")
        .is_err());
}

#[test]
fn sharded_placement_handles_high_density_without_global_fence() {
    let store = ShardedPlacementStore::new("cell-a", 64, 10_000);
    let host = botcontracts::placement::HostRecord {
        host_id: "host-1".to_string(),
        address: "host-1.cell.example".to_string(),
        state: botcontracts::placement::HostState::Ready,
        cpu_millicores_total: 128_000,
        cpu_millicores_used: 0,
        memory_mb_total: 524_288,
        memory_mb_used: 0,
        disk_mb_total: 4_000_000,
        disk_mb_used: 0,
        active_vms: 0,
        max_vms: 4_000,
        labels: vec!["incus".to_string()],
        version: "7.1.3".to_string(),
        last_heartbeat_ms: 1_000,
        reserved_headroom_percent: 10,
    };
    store
        .register_host(host)
        .unwrap_or_else(|error| panic!("{error}"));
    for index in 0..512 {
        store
            .place(
                botcontracts::placement::WorkloadId::project(format!("p-{index}"), "production"),
                None,
                &["incus".to_string()],
                "gbdrive://cell-a/workspaces",
                "incus:7.1.3",
                1_100,
            )
            .unwrap_or_else(|error| panic!("{error}"));
    }
    let counts = store.shard_placement_counts();
    assert_eq!(counts.iter().sum::<usize>(), 512);
    assert!(counts.iter().filter(|count| **count > 0).count() > 4);
    let workload = botcontracts::placement::WorkloadId::project("p-0", "production");
    let placement = store.placement(&workload).unwrap_or_else(|| panic!("missing"));
    assert!(store
        .authorize_command(&workload, "host-1", placement.placement_generation, 1_200)
        .is_ok());
    assert!(store
        .authorize_command(&workload, "host-1", placement.placement_generation + 1, 1_200)
        .is_err());
}

#[test]
fn tiered_capacity_simulations_pass_and_report_per_cell_regions() {
    for tier in [
        CapacityTier::SingleNode,
        CapacityTier::SingleCell,
        CapacityTier::MultiCell,
        CapacityTier::ProviderScale,
    ] {
        let simulation = simulate_cell_tier(tier)
            .unwrap_or_else(|error| panic!("simulation failed: {error}"));
        assert_eq!(simulation.tier, tier);
        assert!(simulation.cells_total >= 1);
        assert!(simulation.total_nodes >= simulation.cells_total);
        assert_eq!(simulation.postgres_authorities, simulation.cells_total);
        assert!(simulation.mixed_workload_gate_passed, "tier {tier:?} failed gate");
        assert_eq!(simulation.first_exhausted_resource, "none");
        assert!(simulation.simulated_http_p99_ms > 0.0);
        assert!(simulation.simulated_queue_age_p99_ms > 0.0);
        assert!(simulation.max_dimension_utilization <= 1.0);
    }
    let provider = simulate_cell_tier(CapacityTier::ProviderScale)
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(provider.cells_total >= 160);
    assert!(provider.total_nodes > provider.cells_total);
}
