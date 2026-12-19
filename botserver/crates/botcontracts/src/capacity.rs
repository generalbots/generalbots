//! Capacity planning and qualification contracts (#4575).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkloadMix {
    pub registered_accounts: usize,
    pub concurrent_authenticated_users: usize,
    pub persistent_connections: usize,
    pub simultaneous_document_editors: usize,
    pub concurrent_ai_generations: usize,
    pub concurrent_office_conversions: usize,
    pub active_vibe_environments: usize,
    pub requests_per_user_per_minute: f64,
    pub duration_seconds: u64,
}

impl Default for WorkloadMix {
    fn default() -> Self {
        Self {
            registered_accounts: 10_000,
            concurrent_authenticated_users: 2_000,
            persistent_connections: 2_000,
            simultaneous_document_editors: 500,
            concurrent_ai_generations: 100,
            concurrent_office_conversions: 50,
            active_vibe_environments: 100,
            requests_per_user_per_minute: 6.0,
            duration_seconds: 1_800,
        }
    }
}

impl WorkloadMix {
    #[must_use]
    pub fn valid(&self) -> bool {
        self.registered_accounts > 0
            && self.concurrent_authenticated_users <= self.registered_accounts
            && self.persistent_connections <= self.registered_accounts
            && self.simultaneous_document_editors <= self.concurrent_authenticated_users
            && self.concurrent_ai_generations <= self.concurrent_authenticated_users
            && self.concurrent_office_conversions <= self.concurrent_authenticated_users
            && self.active_vibe_environments <= self.registered_accounts
            && self.requests_per_user_per_minute > 0.0
            && self.duration_seconds > 0
    }

    #[must_use]
    pub fn expected_http_requests(&self) -> u64 {
        let per_second = self.concurrent_authenticated_users as f64 * self.requests_per_user_per_minute / 60.0;
        (per_second * self.duration_seconds as f64).round().max(0.0) as u64
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopologySpec {
    pub name: String,
    pub gateways: u32,
    pub realtime_replicas: u32,
    pub office_workers: u32,
    pub inference_workers: u32,
    pub vibe_hosts: u32,
    pub postgres_pool_per_replica: u32,
    pub redis_enabled: bool,
    pub postgres_max_connections: u32,
    pub lost_machine: bool,
}

impl TopologySpec {
    #[must_use]
    pub fn connection_budget(&self) -> u32 {
        let total_replicas = self.gateways
            + self.realtime_replicas
            + self.office_workers
            + self.inference_workers
            + self.vibe_hosts;
        total_replicas.saturating_mul(self.postgres_pool_per_replica)
    }

    #[must_use]
    pub fn within_database_budget(&self) -> bool {
        self.connection_budget() <= self.postgres_max_connections
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LatencySummary {
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CapacityReport {
    pub topology: String,
    pub mix: WorkloadMix,
    pub requested: u64,
    pub started: u64,
    pub completed: u64,
    pub failed: u64,
    pub http_latency: LatencySummary,
    pub first_token_ms: LatencySummary,
    pub queue_age_p99_ms: f64,
    pub first_exhausted_resource: String,
    pub mixed_workload_gate_passed: bool,
    pub endpoint_benchmark_qualified: bool,
    pub notes: Vec<String>,
}

/// Deterministic percentile calculation over integer millisecond samples.
#[must_use]
pub fn percentile_ms(samples: &[u64], percentile: f64) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    let clamped = if percentile.is_nan() {
        0.0
    } else {
        percentile.clamp(0.0, 100.0)
    };
    let rank = (clamped / 100.0) * (sorted.len() - 1) as f64;
    let lower = rank.floor() as usize;
    let upper = rank.ceil() as usize;
    let (Some(low), Some(high)) = (sorted.get(lower), sorted.get(upper)) else {
        return 0.0;
    };
    let fraction = rank - lower as f64;
    *low as f64 + (*high as f64 - *low as f64) * fraction
}

#[must_use]
pub fn summarize_latency(samples: &[u64]) -> LatencySummary {
    LatencySummary {
        p50_ms: percentile_ms(samples, 50.0),
        p95_ms: percentile_ms(samples, 95.0),
        p99_ms: percentile_ms(samples, 99.0),
    }
}

/// Deterministic synthetic-tenant seed for load runners. Never creates
/// real mailboxes or sends external traffic.
#[must_use]
pub fn seed_accounts(count: usize) -> Vec<(String, String)> {
    (0..count)
        .map(|index| {
            let tenant = format!("tenant-{:04}", index / 50);
            let email = format!("load-{index:05}@synthetic.invalid");
            (tenant, email)
        })
        .collect()
}

/// A per-endpoint benchmark alone cannot qualify a mixed workload; this keeps
/// the gate explicit in the model.
#[must_use]
pub fn mixed_workload_gate(
    report: &CapacityReport,
    slo_p99_ms: f64,
    max_error_rate: f64,
) -> bool {
    let error_rate = if report.requested == 0 {
        1.0
    } else {
        report.failed as f64 / report.requested as f64
    };
    report.mixed_workload_gate_passed
        && report.http_latency.p99_ms <= slo_p99_ms
        && error_rate <= max_error_rate
        && report.first_exhausted_resource != "unmeasured"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_mix_is_valid_and_connection_budget_checked() {
        let mix = WorkloadMix::default();
        assert!(mix.valid());
        assert!(mix.expected_http_requests() > 0);
        let topology = TopologySpec {
            name: "lab".to_string(),
            gateways: 2,
            realtime_replicas: 2,
            office_workers: 2,
            inference_workers: 2,
            vibe_hosts: 2,
            postgres_pool_per_replica: 10,
            redis_enabled: true,
            postgres_max_connections: 100,
            lost_machine: false,
        };
        assert_eq!(topology.connection_budget(), 100);
        assert!(topology.within_database_budget());
    }

    #[test]
    fn percentiles_and_seed_are_deterministic() {
        let samples = vec![10, 20, 30, 40, 50, 60, 70, 80, 90, 100];
        let summary = summarize_latency(&samples);
        assert!((summary.p50_ms - 55.0).abs() < f64::EPSILON);
        assert!(summary.p99_ms >= summary.p95_ms);
        let accounts = seed_accounts(100);
        assert_eq!(accounts.len(), 100);
        assert_eq!(accounts.first().map(|a| a.0.as_str()), Some("tenant-0000"));
        assert_eq!(accounts.last().map(|a| a.0.as_str()), Some("tenant-0001"));
    }
}
