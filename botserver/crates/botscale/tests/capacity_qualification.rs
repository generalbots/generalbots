//! Offline capacity qualification checks (#4575).

use botcontracts::capacity::{TopologySpec, WorkloadMix};
use botscale::capacity::{evaluate_report, simulate_capacity};

fn topology(lost_machine: bool) -> TopologySpec {
    TopologySpec {
        name: "lab-two-replicas".to_string(),
        gateways: 2,
        realtime_replicas: 2,
        office_workers: 12,
        inference_workers: 16,
        vibe_hosts: 4,
        postgres_pool_per_replica: 8,
        redis_enabled: true,
        postgres_max_connections: 300,
        lost_machine,
    }
}

#[test]
fn mixed_workload_capacity_gate_requires_workers_and_machine_headroom() {
    let healthy = simulate_capacity(&topology(false), &WorkloadMix::default());
    assert!(healthy.mixed_workload_gate_passed);
    assert!(evaluate_report(&healthy));
    assert_eq!(healthy.first_exhausted_resource, "none");
    assert!(!healthy.endpoint_benchmark_qualified);

    let lost = simulate_capacity(&topology(true), &WorkloadMix::default());
    assert!(!lost.mixed_workload_gate_passed);
    assert!(!evaluate_report(&lost));

    let mut endpoint_only = topology(false);
    endpoint_only.office_workers = 0;
    endpoint_only.inference_workers = 0;
    let report = simulate_capacity(&endpoint_only, &WorkloadMix::default());
    assert!(!report.endpoint_benchmark_qualified);
    assert!(!report.mixed_workload_gate_passed);
    assert_eq!(
        report.first_exhausted_resource,
        "office_and_inference_workers_absent"
    );
}
