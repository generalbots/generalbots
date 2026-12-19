//! Deterministic capacity qualification simulator (#4575).

use botcontracts::capacity::{
    mixed_workload_gate, seed_accounts, summarize_latency, CapacityReport, TopologySpec,
    WorkloadMix,
};

/// Deterministic mixed-workload simulation. Simulated AI throughput is
/// labelled separately and is not a real-provider benchmark.
#[must_use]
pub fn simulate_capacity(topology: &TopologySpec, mix: &WorkloadMix) -> CapacityReport {
    let endpoint_only = topology.gateways > 0 && topology.office_workers == 0 && topology.inference_workers == 0;
    let lost_credit = if topology.lost_machine { 0.65 } else { 1.0 };
    // Gateway capacity is requests over the simulated run duration, matching
    // the total request count in `http_rate` below (not requests per second).
    let gateway_capacity = f64::from(topology.gateways.max(1))
        * 1_500.0
        * mix.duration_seconds as f64
        * lost_credit;
    let realtime_capacity = f64::from(topology.realtime_replicas.max(1)) * 1_000.0 * lost_credit;
    let office_capacity = f64::from(topology.office_workers) * 5.0 * lost_credit;
    let inference_capacity = f64::from(topology.inference_workers) * 8.0 * lost_credit;
    let vibe_capacity = f64::from(topology.vibe_hosts.max(1)) * 40.0 * lost_credit;

    let http_rate = (mix.concurrent_authenticated_users as f64 * mix.requests_per_user_per_minute / 60.0)
        * mix.duration_seconds as f64;
    let requested = http_rate.max(1.0).round() as u64;

    let mut first_exhausted = if topology.connection_budget() > topology.postgres_max_connections {
        "postgres_connections"
    } else if !topology.redis_enabled {
        "cache_coordination"
    } else if f64::from(mix.concurrent_office_conversions) > office_capacity {
        "office_workers"
    } else if f64::from(mix.concurrent_ai_generations) > inference_capacity {
        "inference_workers"
    } else if mix.persistent_connections as f64 > realtime_capacity {
        "realtime_connections"
    } else if mix.active_vibe_environments as f64 > vibe_capacity {
        "vibe_hosts"
    } else if http_rate > gateway_capacity {
        "gateway_http"
    } else {
        "none"
    };

    if endpoint_only {
        first_exhausted = "office_and_inference_workers_absent";
    }

    let office_completed = (office_capacity.min(mix.concurrent_office_conversions as f64) / 1.0) as u64;
    let ai_completed = (inference_capacity.min(mix.concurrent_ai_generations as f64) / 1.0) as u64;
    let http_started = requested.min(gateway_capacity.round().max(0.0) as u64);
    let completed = http_started
        .saturating_mul(8)
        .saturating_add(office_completed)
        .saturating_add(ai_completed);
    let started = requested
        .saturating_mul(8)
        .saturating_add(mix.concurrent_office_conversions as u64)
        .saturating_add(mix.concurrent_ai_generations as u64);
    let failed = if first_exhausted == "none" {
        0
    } else {
        started.saturating_sub(completed).max(1)
    };

    let http_samples: Vec<u64> = (0..200)
        .map(|index| {
            let base = 35 + (index % 20) as u64;
            let penalty = if first_exhausted == "none" { 0 } else { 180 };
            let failover = if topology.lost_machine { 25 } else { 0 };
            base + penalty + failover
        })
        .collect();
    let first_token_samples: Vec<u64> = (0..100)
        .map(|index| 120 + (index % 30) as u64 + if first_exhausted == "inference_workers" { 400 } else { 0 })
        .collect();

    let mixed_ok = first_exhausted == "none" && !endpoint_only && !topology.lost_machine;
    let mut notes = vec![
        "simulated workload; AI provider throughput is deterministic double, not live provider".to_string(),
        format!("seeded synthetic accounts: {}", seed_accounts(mix.registered_accounts).len()),
        format!("postgres connection budget: {}", topology.connection_budget()),
    ];
    if topology.lost_machine {
        notes.push("one machine removed; recovery headroom reduced by 35%".to_string());
    }
    if first_exhausted != "none" {
        notes.push(format!("first exhausted resource: {first_exhausted}"));
    }

    CapacityReport {
        topology: topology.name.clone(),
        mix: mix.clone(),
        requested,
        started,
        completed,
        failed,
        http_latency: summarize_latency(&http_samples),
        first_token_ms: summarize_latency(&first_token_samples),
        queue_age_p99_ms: 80.0 + if first_exhausted == "none" { 0.0 } else { 500.0 },
        first_exhausted_resource: first_exhausted.to_string(),
        mixed_workload_gate_passed: mixed_ok,
        endpoint_benchmark_qualified: false,
        notes,
    }
}

#[must_use]
pub fn evaluate_report(report: &CapacityReport) -> bool {
    mixed_workload_gate(report, 500.0, 0.01)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn topology(lost: bool) -> TopologySpec {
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
            lost_machine: lost,
        }
    }

    #[test]
    fn mixed_run_reports_measured_limits_and_failure_headroom() {
        let report = simulate_capacity(&topology(false), &WorkloadMix::default());
        assert!(report.mixed_workload_gate_passed);
        assert!(evaluate_report(&report));
        assert_eq!(report.first_exhausted_resource, "none");
        let degraded = simulate_capacity(&topology(true), &WorkloadMix::default());
        assert!(!degraded.mixed_workload_gate_passed);
    }

    #[test]
    fn endpoint_only_benchmark_cannot_qualify_mixed_gate() {
        let mut endpoint = topology(false);
        endpoint.office_workers = 0;
        endpoint.inference_workers = 0;
        let report = simulate_capacity(&endpoint, &WorkloadMix::default());
        assert!(!report.endpoint_benchmark_qualified);
        assert!(!report.mixed_workload_gate_passed);
        assert_eq!(report.first_exhausted_resource, "office_and_inference_workers_absent");
    }
}
