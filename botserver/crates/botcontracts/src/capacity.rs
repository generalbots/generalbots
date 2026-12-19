//! Capacity planning and qualification contracts (#4575).

use serde::{Deserialize, Serialize};

use crate::cell::{MAX_EVENT_PARTITIONS, MAX_PLACEMENT_SHARDS};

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

/// Capacity qualification tier. Provider-scale targets are per-cell/region
/// calculations, never a single global server count. Counts are engineering
/// targets to qualify, not guarantees until measured on real hardware.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapacityTier {
    SingleNode,
    SingleCell,
    MultiCell,
    ProviderScale,
}

impl CapacityTier {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::SingleNode => "single_node",
            Self::SingleCell => "single_cell",
            Self::MultiCell => "multi_cell",
            Self::ProviderScale => "provider_scale",
        }
    }
}

/// Resource-aware Vibe environment density. `allocatable_*` values are the
/// host budget the operator is willing to allocate (physical capacity times an
/// explicit CPU-overcommit policy for container workloads), not raw hardware
/// specs; all densities are qualification targets to measure per workload tier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VibeEnvironmentDensity {
    pub allocatable_cpu_millicores: u32,
    pub allocatable_memory_mb: u64,
    pub allocatable_disk_mb: u64,
    pub cpu_millicores_per_environment: u32,
    pub memory_mb_per_environment: u64,
    pub disk_mb_per_environment: u64,
    pub max_environments_per_host: u32,
}

impl VibeEnvironmentDensity {
    /// Lightweight agent/container sandbox (for example 250m CPU, 512 MiB RAM,
    /// 2 GiB copy-on-write root/workspace delta, pre-baked image).
    #[must_use]
    pub fn light_agent_container() -> Self {
        Self {
            allocatable_cpu_millicores: 512_000,
            allocatable_memory_mb: 524_288,
            allocatable_disk_mb: 4_000_000,
            cpu_millicores_per_environment: 250,
            memory_mb_per_environment: 512,
            disk_mb_per_environment: 2_048,
            max_environments_per_host: 1_024,
        }
    }

    /// Standard interactive workspace/Incus container (1 CPU, 1 GiB RAM,
    /// 4 GiB isolated disk delta) with the same allocatable host budget.
    #[must_use]
    pub fn standard_workspace() -> Self {
        Self {
            allocatable_cpu_millicores: 512_000,
            allocatable_memory_mb: 524_288,
            allocatable_disk_mb: 4_000_000,
            cpu_millicores_per_environment: 1_000,
            memory_mb_per_environment: 1_024,
            disk_mb_per_environment: 4_096,
            max_environments_per_host: 512,
        }
    }

    /// Heavy project environment (2 CPU, 4 GiB RAM, 8 GiB disk delta).
    #[must_use]
    pub fn heavy_workspace() -> Self {
        Self {
            allocatable_cpu_millicores: 512_000,
            allocatable_memory_mb: 524_288,
            allocatable_disk_mb: 4_000_000,
            cpu_millicores_per_environment: 2_000,
            memory_mb_per_environment: 4_096,
            disk_mb_per_environment: 8_192,
            max_environments_per_host: 256,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.allocatable_cpu_millicores == 0
            || self.allocatable_memory_mb == 0
            || self.allocatable_disk_mb == 0
            || self.cpu_millicores_per_environment == 0
            || self.memory_mb_per_environment == 0
            || self.disk_mb_per_environment == 0
            || self.max_environments_per_host == 0
        {
            return Err("vibe density resource values must be positive".to_string());
        }
        if u64::from(self.cpu_millicores_per_environment)
            > u64::from(self.allocatable_cpu_millicores)
            || self.memory_mb_per_environment > self.allocatable_memory_mb
            || self.disk_mb_per_environment > self.allocatable_disk_mb
        {
            return Err(
                "one Vibe environment cannot exceed the host allocatable budget".to_string(),
            );
        }
        Ok(())
    }

    /// Effective environments per host after reserved headroom, bounded by
    /// CPU, memory, disk and the explicit per-host cap.
    #[must_use]
    pub fn environments_per_host(&self, reserved_headroom_percent: u8) -> u64 {
        let headroom = 100_u64.saturating_sub(u64::from(reserved_headroom_percent.min(90)));
        let cpu_capacity = u64::from(self.allocatable_cpu_millicores)
            .saturating_mul(headroom)
            / 100
            / u64::from(self.cpu_millicores_per_environment.max(1));
        let memory_capacity = self.allocatable_memory_mb.saturating_mul(headroom)
            / 100
            / self.memory_mb_per_environment.max(1);
        let disk_capacity = self.allocatable_disk_mb.saturating_mul(headroom)
            / 100
            / self.disk_mb_per_environment.max(1);
        cpu_capacity
            .min(memory_capacity)
            .min(disk_capacity)
            .min(u64::from(self.max_environments_per_host))
    }
}

/// One cell's node layout and explicit per-node concurrency limits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CellNodeProfile {
    pub connection_gateway_nodes: u32,
    pub connection_limit_per_node: u64,
    pub concurrent_operation_limit_per_node: u64,
    pub http_rps_per_node: u64,
    pub document_editors_per_node: u64,
    pub concurrent_ai_per_node: u64,
    pub concurrent_office_per_node: u64,
    pub gateway_nodes: u32,
    pub realtime_replicas: u32,
    pub office_workers: u32,
    pub inference_workers: u32,
    pub vibe_hosts: u32,
    pub vms_per_host: u32,
    pub postgres_pool_per_replica: u32,
    pub postgres_max_connections: u32,
    pub event_partitions: u32,
    pub placement_shards: u32,
    pub reserved_headroom_percent: u8,
}

impl Default for CellNodeProfile {
    fn default() -> Self {
        Self::single_cell_tier()
    }
}

impl CellNodeProfile {
    #[must_use]
    pub fn single_node() -> Self {
        Self {
            connection_gateway_nodes: 1,
            connection_limit_per_node: 2_500,
            concurrent_operation_limit_per_node: 250,
            http_rps_per_node: 600,
            document_editors_per_node: 120,
            concurrent_ai_per_node: 25,
            concurrent_office_per_node: 12,
            gateway_nodes: 1,
            realtime_replicas: 1,
            office_workers: 1,
            inference_workers: 1,
            vibe_hosts: 1,
            vms_per_host: 80,
            postgres_pool_per_replica: 10,
            postgres_max_connections: 150,
            event_partitions: 4,
            placement_shards: 4,
            reserved_headroom_percent: 10,
        }
    }

    /// A single-cell distributed target with explicit per-node limits. This is
    /// intentionally larger than the legacy 2k-connection/10k-account
    /// qualification profile and is qualified per cell, not per installation.
    #[must_use]
    pub fn single_cell_tier() -> Self {
        Self {
            connection_gateway_nodes: 2,
            connection_limit_per_node: 100_000,
            concurrent_operation_limit_per_node: 25_000,
            http_rps_per_node: 20_000,
            document_editors_per_node: 5_000,
            concurrent_ai_per_node: 2_000,
            concurrent_office_per_node: 500,
            gateway_nodes: 2,
            realtime_replicas: 4,
            office_workers: 8,
            inference_workers: 8,
            vibe_hosts: 8,
            vms_per_host: 256,
            postgres_pool_per_replica: 20,
            postgres_max_connections: 1_024,
            event_partitions: 64,
            placement_shards: 32,
            reserved_headroom_percent: 20,
        }
    }

    /// Provider-scale cell profile: larger connection tier, more VMs/host and
    /// bounded per-cell partitions/shards. Values are targets for qualification.
    #[must_use]
    pub fn provider_cell() -> Self {
        Self {
            connection_gateway_nodes: 8,
            connection_limit_per_node: 250_000,
            concurrent_operation_limit_per_node: 60_000,
            http_rps_per_node: 50_000,
            document_editors_per_node: 10_000,
            concurrent_ai_per_node: 5_000,
            concurrent_office_per_node: 1_000,
            gateway_nodes: 4,
            realtime_replicas: 8,
            office_workers: 16,
            inference_workers: 16,
            vibe_hosts: 32,
            vms_per_host: 256,
            postgres_pool_per_replica: 20,
            postgres_max_connections: 4_096,
            event_partitions: 256,
            placement_shards: 128,
            reserved_headroom_percent: 20,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.connection_gateway_nodes == 0
            || self.gateway_nodes == 0
            || self.realtime_replicas == 0
            || self.office_workers == 0
            || self.inference_workers == 0
            || self.vibe_hosts == 0
            || self.vms_per_host == 0
        {
            return Err("cell profile role node counts must be positive".to_string());
        }
        if self.connection_limit_per_node == 0
            || self.concurrent_operation_limit_per_node == 0
            || self.http_rps_per_node == 0
            || self.document_editors_per_node == 0
            || self.concurrent_ai_per_node == 0
            || self.concurrent_office_per_node == 0
        {
            return Err("cell profile per-node limits must be positive".to_string());
        }
        if self.postgres_pool_per_replica == 0 || self.postgres_max_connections == 0 {
            return Err("cell profile postgres pool limits must be positive".to_string());
        }
        if self.event_partitions == 0
            || self.event_partitions > MAX_EVENT_PARTITIONS
            || (self.event_partitions & (self.event_partitions - 1)) != 0
        {
            return Err(format!(
                "cell profile event partitions must be a power of two up to {MAX_EVENT_PARTITIONS}"
            ));
        }
        if self.placement_shards == 0 || self.placement_shards > MAX_PLACEMENT_SHARDS {
            return Err(format!(
                "cell profile placement shards must be between 1 and {MAX_PLACEMENT_SHARDS}"
            ));
        }
        if self.reserved_headroom_percent > 90 {
            return Err("cell profile reserved headroom must not exceed 90 percent".to_string());
        }
        let total_nodes = u64::from(self.total_nodes_per_cell());
        let budget = total_nodes.saturating_mul(u64::from(self.postgres_pool_per_replica));
        if budget > u64::from(self.postgres_max_connections) {
            return Err(format!(
                "cell postgres connection budget {budget} exceeds {}",
                self.postgres_max_connections
            ));
        }
        Ok(())
    }

    #[must_use]
    pub fn total_nodes_per_cell(&self) -> u32 {
        self.connection_gateway_nodes
            .saturating_add(self.gateway_nodes)
            .saturating_add(self.realtime_replicas)
            .saturating_add(self.office_workers)
            .saturating_add(self.inference_workers)
            .saturating_add(self.vibe_hosts)
    }

    fn headroom_percent(&self) -> u64 {
        100_u64.saturating_sub(u64::from(self.reserved_headroom_percent))
    }

    #[must_use]
    pub fn connection_capacity_per_cell(&self) -> u64 {
        u64::from(self.connection_gateway_nodes)
            .saturating_mul(self.connection_limit_per_node)
            .saturating_mul(self.headroom_percent())
            / 100
    }

    #[must_use]
    pub fn operation_capacity_per_cell(&self) -> u64 {
        u64::from(self.connection_gateway_nodes)
            .saturating_mul(self.concurrent_operation_limit_per_node)
            .saturating_mul(self.headroom_percent())
            / 100
    }

    #[must_use]
    pub fn http_capacity_per_cell(&self) -> u64 {
        u64::from(self.gateway_nodes)
            .saturating_mul(self.http_rps_per_node)
            .saturating_mul(self.headroom_percent())
            / 100
    }

    #[must_use]
    pub fn editor_capacity_per_cell(&self) -> u64 {
        u64::from(self.gateway_nodes)
            .saturating_mul(self.document_editors_per_node)
            .saturating_mul(self.headroom_percent())
            / 100
    }

    #[must_use]
    pub fn ai_capacity_per_cell(&self) -> u64 {
        u64::from(self.inference_workers)
            .saturating_mul(self.concurrent_ai_per_node)
            .saturating_mul(self.headroom_percent())
            / 100
    }

    #[must_use]
    pub fn office_capacity_per_cell(&self) -> u64 {
        u64::from(self.office_workers)
            .saturating_mul(self.concurrent_office_per_node)
            .saturating_mul(self.headroom_percent())
            / 100
    }

    #[must_use]
    pub fn vm_capacity_per_cell(&self) -> u64 {
        u64::from(self.vibe_hosts)
            .saturating_mul(u64::from(self.vms_per_host))
            .saturating_mul(self.headroom_percent())
            / 100
    }

    #[must_use]
    pub fn vibe_capacity_per_cell(&self, density: &VibeEnvironmentDensity) -> u64 {
        u64::from(self.vibe_hosts)
            .saturating_mul(density.environments_per_host(self.reserved_headroom_percent))
    }
}

/// Global demand that must be sharded across cells/regions. Concurrent
/// connections and active operations are separate from registered accounts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RegionalDemand {
    pub registered_accounts: u64,
    pub persistent_connections: u64,
    pub concurrent_operations: u64,
    pub http_requests_per_second: f64,
    pub simultaneous_document_editors: u64,
    pub concurrent_ai_generations: u64,
    pub concurrent_office_conversions: u64,
    pub active_vibe_environments: u64,
    pub regions: Vec<String>,
    pub min_cells_per_region: u32,
    pub tolerate_one_cell_loss: bool,
}

impl RegionalDemand {
    #[must_use]
    pub fn single_node() -> Self {
        Self {
            registered_accounts: 10_000,
            persistent_connections: 2_000,
            concurrent_operations: 200,
            http_requests_per_second: 150.0,
            simultaneous_document_editors: 100,
            concurrent_ai_generations: 20,
            concurrent_office_conversions: 10,
            active_vibe_environments: 64,
            regions: vec!["default".to_string()],
            min_cells_per_region: 1,
            tolerate_one_cell_loss: false,
        }
    }

    #[must_use]
    pub fn single_cell() -> Self {
        Self {
            registered_accounts: 500_000,
            persistent_connections: 100_000,
            concurrent_operations: 25_000,
            http_requests_per_second: 20_000.0,
            simultaneous_document_editors: 5_000,
            concurrent_ai_generations: 2_000,
            concurrent_office_conversions: 500,
            active_vibe_environments: 1_000,
            regions: vec!["local-region".to_string()],
            min_cells_per_region: 1,
            tolerate_one_cell_loss: false,
        }
    }

    #[must_use]
    pub fn multi_cell() -> Self {
        Self {
            registered_accounts: 10_000_000,
            persistent_connections: 2_500_000,
            concurrent_operations: 600_000,
            http_requests_per_second: 500_000.0,
            simultaneous_document_editors: 100_000,
            concurrent_ai_generations: 40_000,
            concurrent_office_conversions: 10_000,
            active_vibe_environments: 50_000,
            regions: vec![
                "us-east".to_string(),
                "eu-west".to_string(),
                "ap-south".to_string(),
            ],
            min_cells_per_region: 2,
            tolerate_one_cell_loss: true,
        }
    }

    #[must_use]
    pub fn provider_scale() -> Self {
        Self {
            registered_accounts: 1_000_000_000,
            persistent_connections: 20_000_000,
            concurrent_operations: 5_000_000,
            http_requests_per_second: 1_500_000.0,
            simultaneous_document_editors: 250_000,
            concurrent_ai_generations: 50_000,
            concurrent_office_conversions: 10_000,
            active_vibe_environments: 1_000_000,
            regions: vec![
                "us-east".to_string(),
                "us-west".to_string(),
                "eu-west".to_string(),
                "ap-south".to_string(),
            ],
            min_cells_per_region: 3,
            tolerate_one_cell_loss: true,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.registered_accounts == 0 {
            return Err("registered accounts must be positive".to_string());
        }
        if self.persistent_connections == 0
            || self.concurrent_operations == 0
            || self.simultaneous_document_editors == 0
            || self.concurrent_ai_generations == 0
            || self.concurrent_office_conversions == 0
            || self.active_vibe_environments == 0
        {
            return Err("all concurrent workload demand fields must be positive".to_string());
        }
        if !self.http_requests_per_second.is_finite() || self.http_requests_per_second <= 0.0 {
            return Err("http requests per second must be finite and positive".to_string());
        }
        if self.regions.is_empty()
            || self.regions.iter().any(|region| region.trim().is_empty())
            || self.min_cells_per_region == 0
        {
            return Err("at least one named region and one cell per region are required".to_string());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CellCapacityRequest {
    pub tier: CapacityTier,
    pub demand: RegionalDemand,
    pub cell: CellNodeProfile,
}

impl CellCapacityRequest {
    pub fn validate(&self) -> Result<(), String> {
        self.demand.validate()?;
        self.cell.validate()
    }

    #[must_use]
    pub fn preset(tier: CapacityTier) -> Self {
        match tier {
            CapacityTier::SingleNode => Self {
                tier,
                demand: RegionalDemand::single_node(),
                cell: CellNodeProfile::single_node(),
            },
            CapacityTier::SingleCell => Self {
                tier,
                demand: RegionalDemand::single_cell(),
                cell: CellNodeProfile::single_cell_tier(),
            },
            CapacityTier::MultiCell => Self {
                tier,
                demand: RegionalDemand::multi_cell(),
                cell: CellNodeProfile::single_cell_tier(),
            },
            CapacityTier::ProviderScale => Self {
                tier,
                demand: RegionalDemand::provider_scale(),
                cell: CellNodeProfile::provider_cell(),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapacityDimension {
    pub name: String,
    pub demand: u64,
    pub capacity_per_cell: u64,
    pub cells_required: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapacityTotals {
    pub connection_gateway_nodes: u64,
    pub gateway_nodes: u64,
    pub realtime_replicas: u64,
    pub office_workers: u64,
    pub inference_workers: u64,
    pub vibe_hosts: u64,
    pub total_nodes: u64,
    pub event_partitions: u64,
    pub placement_shards: u64,
    pub postgres_authorities: u64,
    pub redis_namespaces: u64,
    pub storage_prefixes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegionCapacityPlan {
    pub region_id: String,
    pub cells: u64,
    pub connection_gateway_nodes: u64,
    pub gateway_nodes: u64,
    pub realtime_replicas: u64,
    pub office_workers: u64,
    pub inference_workers: u64,
    pub vibe_hosts: u64,
    pub total_nodes: u64,
    pub event_partitions: u64,
    pub placement_shards: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CellCapacityPlan {
    pub tier: CapacityTier,
    pub demand: RegionalDemand,
    pub cell: CellNodeProfile,
    pub dimensions: Vec<CapacityDimension>,
    pub cells_per_region: u64,
    pub cells_total: u64,
    pub regions: Vec<RegionCapacityPlan>,
    pub totals: CapacityTotals,
    pub bottlenecks: Vec<String>,
    pub notes: Vec<String>,
}

fn ceil_div(demand: u64, capacity: u64) -> u64 {
    if capacity == 0 {
        return u64::MAX;
    }
    demand.saturating_add(capacity.saturating_sub(1)) / capacity
}

fn ceil_div_rate(demand: f64, capacity: u64) -> u64 {
    if capacity == 0 || !demand.is_finite() {
        return u64::MAX;
    }
    (demand / capacity as f64).ceil().max(1.0) as u64
}

/// Compute cells/regions and node totals from explicit per-node/per-cell
/// capacity limits. This is the planning step that replaces a single global
/// server-count estimate with `cells × per-cell infrastructure`.
pub fn plan_cell_capacity(request: &CellCapacityRequest) -> Result<CellCapacityPlan, String> {
    plan_cell_capacity_for_vibe(request, request.cell.vm_capacity_per_cell())
}

/// Same planner with a resource-aware Vibe environment density model. Use this
/// to evaluate lightweight containers, idle scale-to-zero and higher host
/// density instead of assuming the legacy `vms_per_host` target.
pub fn plan_cell_capacity_with_vibe_density(
    request: &CellCapacityRequest,
    density: &VibeEnvironmentDensity,
) -> Result<CellCapacityPlan, String> {
    density.validate()?;
    request.validate()?;
    let vibe_capacity = request.cell.vibe_capacity_per_cell(density);
    if vibe_capacity == 0 {
        return Err(
            "vibe density yields zero environments per cell after reserved headroom".to_string(),
        );
    }
    let mut plan = plan_cell_capacity_for_vibe(request, vibe_capacity)?;
    plan.notes.push(format!(
        "Vibe density model: {} environment(s)/host ({} hosts/cell) -> {} environments/cell; limited by CPU/memory/disk/max-per-host",
        density.environments_per_host(request.cell.reserved_headroom_percent),
        request.cell.vibe_hosts,
        vibe_capacity
    ));
    Ok(plan)
}

fn plan_cell_capacity_for_vibe(
    request: &CellCapacityRequest,
    vibe_capacity_per_cell: u64,
) -> Result<CellCapacityPlan, String> {
    request.validate()?;
    let cell = &request.cell;
    let demand = &request.demand;
    let dimensions = vec![
        CapacityDimension {
            name: "persistent_connections".to_string(),
            demand: demand.persistent_connections,
            capacity_per_cell: cell.connection_capacity_per_cell(),
            cells_required: ceil_div(
                demand.persistent_connections,
                cell.connection_capacity_per_cell(),
            ),
        },
        CapacityDimension {
            name: "concurrent_operations".to_string(),
            demand: demand.concurrent_operations,
            capacity_per_cell: cell.operation_capacity_per_cell(),
            cells_required: ceil_div(
                demand.concurrent_operations,
                cell.operation_capacity_per_cell(),
            ),
        },
        CapacityDimension {
            name: "http_requests_per_second".to_string(),
            demand: demand.http_requests_per_second.round().max(1.0) as u64,
            capacity_per_cell: cell.http_capacity_per_cell(),
            cells_required: ceil_div_rate(
                demand.http_requests_per_second,
                cell.http_capacity_per_cell(),
            ),
        },
        CapacityDimension {
            name: "document_editors".to_string(),
            demand: demand.simultaneous_document_editors,
            capacity_per_cell: cell.editor_capacity_per_cell(),
            cells_required: ceil_div(
                demand.simultaneous_document_editors,
                cell.editor_capacity_per_cell(),
            ),
        },
        CapacityDimension {
            name: "ai_generations".to_string(),
            demand: demand.concurrent_ai_generations,
            capacity_per_cell: cell.ai_capacity_per_cell(),
            cells_required: ceil_div(
                demand.concurrent_ai_generations,
                cell.ai_capacity_per_cell(),
            ),
        },
        CapacityDimension {
            name: "office_conversions".to_string(),
            demand: demand.concurrent_office_conversions,
            capacity_per_cell: cell.office_capacity_per_cell(),
            cells_required: ceil_div(
                demand.concurrent_office_conversions,
                cell.office_capacity_per_cell(),
            ),
        },
        CapacityDimension {
            name: "active_vibe_environments".to_string(),
            demand: demand.active_vibe_environments,
            capacity_per_cell: vibe_capacity_per_cell,
            cells_required: ceil_div(
                demand.active_vibe_environments,
                vibe_capacity_per_cell,
            ),
        },
    ];
    let required_cells = dimensions
        .iter()
        .map(|dimension| dimension.cells_required)
        .max()
        .unwrap_or(1)
        .max(1);
    let max_cells = dimensions
        .iter()
        .find(|dimension| dimension.cells_required == required_cells)
        .map(|dimension| dimension.cells_required)
        .unwrap_or(1);
    let bottlenecks: Vec<String> = dimensions
        .iter()
        .filter(|dimension| dimension.cells_required == max_cells)
        .map(|dimension| dimension.name.clone())
        .collect();
    let region_count = demand.regions.len() as u64;
    let mut cells_required_with_scope = required_cells;
    if demand.tolerate_one_cell_loss {
        cells_required_with_scope = cells_required_with_scope.saturating_add(region_count);
    }
    let min_cells = region_count.saturating_mul(u64::from(demand.min_cells_per_region));
    let cells_total_target = cells_required_with_scope.max(min_cells);
    let cells_per_region = ceil_div(cells_total_target, region_count);
    let cells_total = cells_per_region.saturating_mul(region_count);

    let mut regions = Vec::with_capacity(demand.regions.len());
    for region_id in &demand.regions {
        regions.push(RegionCapacityPlan {
            region_id: region_id.clone(),
            cells: cells_per_region,
            connection_gateway_nodes: cells_per_region
                .saturating_mul(u64::from(cell.connection_gateway_nodes)),
            gateway_nodes: cells_per_region.saturating_mul(u64::from(cell.gateway_nodes)),
            realtime_replicas: cells_per_region.saturating_mul(u64::from(cell.realtime_replicas)),
            office_workers: cells_per_region.saturating_mul(u64::from(cell.office_workers)),
            inference_workers: cells_per_region.saturating_mul(u64::from(cell.inference_workers)),
            vibe_hosts: cells_per_region.saturating_mul(u64::from(cell.vibe_hosts)),
            total_nodes: cells_per_region
                .saturating_mul(u64::from(cell.total_nodes_per_cell())),
            event_partitions: cells_per_region
                .saturating_mul(u64::from(cell.event_partitions)),
            placement_shards: cells_per_region
                .saturating_mul(u64::from(cell.placement_shards)),
        });
    }
    let totals = CapacityTotals {
        connection_gateway_nodes: cells_total
            .saturating_mul(u64::from(cell.connection_gateway_nodes)),
        gateway_nodes: cells_total.saturating_mul(u64::from(cell.gateway_nodes)),
        realtime_replicas: cells_total.saturating_mul(u64::from(cell.realtime_replicas)),
        office_workers: cells_total.saturating_mul(u64::from(cell.office_workers)),
        inference_workers: cells_total.saturating_mul(u64::from(cell.inference_workers)),
        vibe_hosts: cells_total.saturating_mul(u64::from(cell.vibe_hosts)),
        total_nodes: cells_total.saturating_mul(u64::from(cell.total_nodes_per_cell())),
        event_partitions: cells_total.saturating_mul(u64::from(cell.event_partitions)),
        placement_shards: cells_total.saturating_mul(u64::from(cell.placement_shards)),
        postgres_authorities: cells_total,
        redis_namespaces: cells_total,
        storage_prefixes: cells_total,
    };
    let mut notes = vec![
        "per-cell capacity model; multiply per-cell infrastructure by cells_total".to_string(),
        format!("per-cell connection capacity: {}", cell.connection_capacity_per_cell()),
        format!("per-cell operation capacity: {}", cell.operation_capacity_per_cell()),
        format!("per-cell VM capacity: {}", vibe_capacity_per_cell),
        "each cell owns one PostgreSQL authority, Redis namespace, storage prefix and placement shard set".to_string(),
    ];
    if demand.tolerate_one_cell_loss {
        notes.push(format!(
            "one-cell failure tolerance included: +{region_count} cell(s), one per region"
        ));
    }
    if cells_total > required_cells {
        notes.push(format!(
            "rounded {} required cell(s) up to {} across {} region(s) (min {} per region)",
            required_cells,
            cells_total,
            region_count,
            demand.min_cells_per_region
        ));
    }
    Ok(CellCapacityPlan {
        tier: request.tier,
        demand: demand.clone(),
        cell: cell.clone(),
        dimensions,
        cells_per_region,
        cells_total,
        regions,
        totals,
        bottlenecks,
        notes,
    })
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
    fn cell_plan_scales_per_cell_and_separates_accounts_from_connections() {
        let mut request = CellCapacityRequest::preset(CapacityTier::ProviderScale);
        let plan = plan_cell_capacity(&request).unwrap_or_else(|error| panic!("{error}"));
        assert!(plan.cells_total > 1);
        assert_eq!(plan.regions.len(), request.demand.regions.len());
        assert_eq!(
            plan.totals.total_nodes,
            plan.cells_total * u64::from(request.cell.total_nodes_per_cell())
        );
        assert_eq!(plan.totals.postgres_authorities, plan.cells_total);
        assert_eq!(plan.totals.redis_namespaces, plan.cells_total);
        assert_eq!(plan.totals.storage_prefixes, plan.cells_total);
        assert!(!plan.bottlenecks.is_empty());

        request.demand.registered_accounts *= 10;
        let same_accounts = plan_cell_capacity(&request).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(same_accounts.cells_total, plan.cells_total);
        request.demand.persistent_connections = request
            .demand
            .persistent_connections
            .saturating_mul(2);
        let more_connections = plan_cell_capacity(&request).unwrap_or_else(|error| panic!("{error}"));
        assert!(more_connections.cells_total >= plan.cells_total);
        assert!(more_connections
            .dimensions
            .iter()
            .any(|dimension| dimension.name == "persistent_connections"));
    }

    #[test]
    fn tier_presets_validate_and_provider_scale_has_no_global_single_authority() {
        for tier in [
            CapacityTier::SingleNode,
            CapacityTier::SingleCell,
            CapacityTier::MultiCell,
            CapacityTier::ProviderScale,
        ] {
            let request = CellCapacityRequest::preset(tier);
            let plan = plan_cell_capacity(&request).unwrap_or_else(|error| panic!("{error}"));
            assert_eq!(plan.tier, tier);
            assert!(plan.cells_total >= 1);
            assert_eq!(
                plan.totals.postgres_authorities,
                plan.cells_total,
                "each cell owns its authority"
            );
        }
        let provider = plan_cell_capacity(&CellCapacityRequest::preset(CapacityTier::ProviderScale))
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(provider.cells_total >= 4);
        assert!(provider.totals.total_nodes > provider.cells_total);
        assert!(provider
            .notes
            .iter()
            .any(|note| note.contains("one-cell failure tolerance")));
    }

    #[test]
    fn vibe_density_model_reduces_cells_for_light_containers_and_size_to_zero() {
        let request = CellCapacityRequest::preset(CapacityTier::ProviderScale);
        let default_plan = plan_cell_capacity(&request)
            .unwrap_or_else(|error| panic!("{error}"));
        let light = VibeEnvironmentDensity::light_agent_container();
        let standard = VibeEnvironmentDensity::standard_workspace();
        let heavy = VibeEnvironmentDensity::heavy_workspace();
        assert_eq!(light.environments_per_host(20), 819);
        assert_eq!(standard.environments_per_host(20), 409);
        let light_plan = plan_cell_capacity_with_vibe_density(&request, &light)
            .unwrap_or_else(|error| panic!("{error}"));
        let standard_plan = plan_cell_capacity_with_vibe_density(&request, &standard)
            .unwrap_or_else(|error| panic!("{error}"));
        let heavy_plan = plan_cell_capacity_with_vibe_density(&request, &heavy)
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(light_plan.cells_total < standard_plan.cells_total);
        assert!(standard_plan.cells_total < default_plan.cells_total);
        assert!(heavy_plan.cells_total > default_plan.cells_total);
        assert_eq!(light_plan.cells_total, 44);
        assert_eq!(standard_plan.cells_total, 84);
        assert_eq!(light_plan.totals.postgres_authorities, light_plan.cells_total);
        assert!(light_plan
            .notes
            .iter()
            .any(|note| note.contains("Vibe density model")));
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
