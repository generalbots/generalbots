//! Vibe/agent VM placement and host fencing contracts (#4563/#4564/#4565).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkloadKind {
    AgentHome,
    ProjectEnvironment,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WorkloadId {
    pub kind: WorkloadKind,
    pub owner_id: String,
    pub environment: String,
}

impl WorkloadId {
    #[must_use]
    pub fn agent_home(user_id: impl Into<String>) -> Self {
        Self {
            kind: WorkloadKind::AgentHome,
            owner_id: user_id.into(),
            environment: "home".to_string(),
        }
    }

    #[must_use]
    pub fn project(project_id: impl Into<String>, environment: impl Into<String>) -> Self {
        Self {
            kind: WorkloadKind::ProjectEnvironment,
            owner_id: project_id.into(),
            environment: environment.into(),
        }
    }

    #[must_use]
    pub fn stable_key(&self) -> String {
        format!(
            "{}:{}:{}",
            match self.kind {
                WorkloadKind::AgentHome => "agent",
                WorkloadKind::ProjectEnvironment => "project",
            },
            self.owner_id,
            self.environment
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DesiredState {
    Running,
    Stopped,
    Suspended,
    Deleted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObservedState {
    Unknown,
    Starting,
    Running,
    Stopped,
    Suspended,
    Failed,
    Draining,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VmPlacement {
    pub vm_id: String,
    pub workload: WorkloadId,
    pub host_id: String,
    pub desired_state: DesiredState,
    pub observed_state: ObservedState,
    pub placement_generation: u64,
    pub lease_owner: String,
    pub lease_expiration_ms: i64,
    pub storage_reference: String,
    pub image_version: String,
    pub last_heartbeat_ms: i64,
}

impl VmPlacement {
    /// A host operation is valid only while the host owns the current fence
    /// generation and its lease has not expired.
    #[must_use]
    pub fn accepts_command(&self, host_id: &str, generation: u64, now_ms: i64) -> bool {
        self.host_id.as_str() == host_id
            && self.placement_generation == generation
            && self.lease_owner.as_str() == host_id
            && now_ms < self.lease_expiration_ms
    }

    /// Moving a workload always increments the fence token so a disconnected
    /// old owner rejects commands after recovery.
    pub fn move_to(&mut self, new_host: &str, lease_expiration_ms: i64, now_ms: i64) -> Result<u64, String> {
        if new_host.trim().is_empty() {
            return Err("new host is required".to_string());
        }
        if self.storage_reference.trim().is_empty() {
            return Err("durable storage reference is required for failover".to_string());
        }
        self.host_id = new_host.to_string();
        self.placement_generation = self.placement_generation.saturating_add(1);
        self.lease_owner = new_host.to_string();
        self.lease_expiration_ms = lease_expiration_ms;
        self.last_heartbeat_ms = now_ms;
        self.observed_state = ObservedState::Starting;
        Ok(self.placement_generation)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostState {
    Ready,
    Draining,
    Maintenance,
    Revoked,
    Unreachable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostRecord {
    pub host_id: String,
    pub address: String,
    pub state: HostState,
    pub cpu_millicores_total: u32,
    pub cpu_millicores_used: u32,
    pub memory_mb_total: u64,
    pub memory_mb_used: u64,
    pub disk_mb_total: u64,
    pub disk_mb_used: u64,
    pub active_vms: u32,
    pub max_vms: u32,
    pub labels: Vec<String>,
    pub version: String,
    pub last_heartbeat_ms: i64,
    pub reserved_headroom_percent: u8,
}

impl HostRecord {
    #[must_use]
    pub fn eligible(&self, required_labels: &[String], now_ms: i64, heartbeat_ttl_ms: i64) -> bool {
        if self.state != HostState::Ready {
            return false;
        }
        if now_ms.saturating_sub(self.last_heartbeat_ms) > heartbeat_ttl_ms {
            return false;
        }
        if self.active_vms >= self.max_vms {
            return false;
        }
        let headroom = self.reserved_headroom_percent.min(90) as u64;
        let usable_mem = self.memory_mb_total.saturating_mul(100 - headroom) / 100;
        if self.memory_mb_used >= usable_mem {
            return false;
        }
        let usable_cpu = u64::from(self.cpu_millicores_total).saturating_mul(100 - headroom) / 100;
        if u64::from(self.cpu_millicores_used) >= usable_cpu {
            return false;
        }
        let usable_disk = self.disk_mb_total.saturating_mul(100 - headroom) / 100;
        if self.disk_mb_used >= usable_disk {
            return false;
        }
        required_labels
            .iter()
            .all(|label| self.labels.iter().any(|present| present == label))
    }

    #[must_use]
    pub fn free_score(&self) -> u64 {
        let mem_free = self.memory_mb_total.saturating_sub(self.memory_mb_used);
        let cpu_free = u64::from(self.cpu_millicores_total.saturating_sub(self.cpu_millicores_used));
        let disk_free = self.disk_mb_total.saturating_sub(self.disk_mb_used);
        mem_free.saturating_add(cpu_free).saturating_add(disk_free / 100)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlacementDecision {
    pub workload: WorkloadId,
    pub host_id: String,
    pub generation: u64,
    pub reason: String,
}

/// Deterministic capacity-aware placement: prefer the requested affinity host
/// while healthy/capable, then bin-pack onto the eligible host with most free
/// capacity. Active VMs are not moved merely to balance numbers.
#[must_use]
pub fn choose_host(
    workload: &WorkloadId,
    hosts: &[HostRecord],
    preferred_host: Option<&str>,
    required_labels: &[String],
    now_ms: i64,
    heartbeat_ttl_ms: i64,
) -> Option<PlacementDecision> {
    if let Some(preferred) = preferred_host {
        if let Some(host) = hosts
            .iter()
            .find(|host| host.host_id.as_str() == preferred && host.eligible(required_labels, now_ms, heartbeat_ttl_ms))
        {
            return Some(PlacementDecision {
                workload: workload.clone(),
                host_id: host.host_id.clone(),
                generation: 1,
                reason: "soft affinity on healthy host".to_string(),
            });
        }
    }
    hosts
        .iter()
        .filter(|host| host.eligible(required_labels, now_ms, heartbeat_ttl_ms))
        .max_by_key(|host| host.free_score())
        .map(|host| PlacementDecision {
            workload: workload.clone(),
            host_id: host.host_id.clone(),
            generation: 1,
            reason: "capacity-aware placement".to_string(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(id: &str, state: HostState, heartbeat: i64) -> HostRecord {
        HostRecord {
            host_id: id.to_string(),
            address: format!("{id}.internal"),
            state,
            cpu_millicores_total: 4_000,
            cpu_millicores_used: 1_000,
            memory_mb_total: 8_192,
            memory_mb_used: 2_048,
            disk_mb_total: 100_000,
            disk_mb_used: 10_000,
            active_vms: 1,
            max_vms: 10,
            labels: vec!["incus".to_string()],
            version: "7.1.3".to_string(),
            last_heartbeat_ms: heartbeat,
            reserved_headroom_percent: 10,
        }
    }

    #[test]
    fn fence_rejects_stale_owner_after_move() {
        let mut placement = VmPlacement {
            vm_id: "vm-1".to_string(),
            workload: WorkloadId::project("p1", "prod"),
            host_id: "host-a".to_string(),
            desired_state: DesiredState::Running,
            observed_state: ObservedState::Running,
            placement_generation: 7,
            lease_owner: "host-a".to_string(),
            lease_expiration_ms: 1_000,
            storage_reference: "gbdrive://workspaces/p1".to_string(),
            image_version: "v1".to_string(),
            last_heartbeat_ms: 900,
        };
        assert!(placement.accepts_command("host-a", 7, 950));
        let generation = placement
            .move_to("host-c", 3_000, 1_100)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(generation, 8);
        assert!(!placement.accepts_command("host-a", 7, 1_200));
        assert!(placement.accepts_command("host-c", 8, 1_200));
    }

    #[test]
    fn draining_and_stale_hosts_are_not_selected() {
        let now = 10_000;
        let hosts = vec![
            host("ready", HostState::Ready, now),
            host("draining", HostState::Draining, now),
            host("stale", HostState::Ready, 0),
        ];
        let decision = choose_host(
            &WorkloadId::agent_home("user-1"),
            &hosts,
            Some("draining"),
            &["incus".to_string()],
            now,
            5_000,
        )
        .unwrap_or_else(|| panic!("expected host"));
        assert_eq!(decision.host_id, "ready");
    }
}

#[cfg(test)]
mod headroom_tests {
    use super::*;

    fn host_with(cpu_used: u32, disk_used: u64) -> HostRecord {
        HostRecord {
            host_id: "host-x".to_string(),
            address: "host-x.internal".to_string(),
            state: HostState::Ready,
            cpu_millicores_total: 16_000,
            cpu_millicores_used: cpu_used,
            memory_mb_total: 32_768,
            memory_mb_used: 1_024,
            disk_mb_total: 200_000,
            disk_mb_used: disk_used,
            active_vms: 1,
            max_vms: 256,
            labels: vec!["incus".to_string()],
            version: "7.1.3".to_string(),
            last_heartbeat_ms: 1_000,
            reserved_headroom_percent: 20,
        }
    }

    #[test]
    fn placement_rejects_hosts_without_cpu_or_disk_headroom() {
        assert!(host_with(1_000, 1_000).eligible(&["incus".to_string()], 1_100, 5_000));
        // 80% of 16,000 millicores is 12,800; 90% of 200,000 MB is 160,000.
        assert!(!host_with(12_900, 1_000).eligible(&["incus".to_string()], 1_100, 5_000));
        assert!(!host_with(1_000, 160_001).eligible(&["incus".to_string()], 1_100, 5_000));
    }
}
