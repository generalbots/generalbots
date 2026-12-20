//! Cell-scoped sharded Vibe placement reference adapter (#4617).
//!
//! Placement records are sharded by cell + workload key so one hot tenant or
//! project cannot serialize every placement/fencing transaction in a cell.
//! Host records remain cell-local; each shard owns only its placement rows.

use std::collections::HashMap;
use std::sync::Mutex;

use botcontracts::cell::placement_shard_for_key;
use botcontracts::placement::{
    choose_host, DesiredState, HostRecord, HostState, ObservedState, PlacementDecision, VmPlacement,
    WorkloadId,
};

use crate::lock;

struct ShardedState {
    hosts: HashMap<String, HostRecord>,
    shards: Vec<HashMap<String, VmPlacement>>,
    heartbeat_ttl_ms: i64,
}

pub struct ShardedPlacementStore {
    cell_id: String,
    shard_count: u32,
    state: Mutex<ShardedState>,
}

impl ShardedPlacementStore {
    #[must_use]
    pub fn new(cell_id: impl Into<String>, shard_count: u32, heartbeat_ttl_ms: i64) -> Self {
        let shard_count = shard_count.max(1);
        let shards = (0..shard_count)
            .map(|_| HashMap::new())
            .collect::<Vec<HashMap<String, VmPlacement>>>();
        Self {
            cell_id: cell_id.into(),
            shard_count,
            state: Mutex::new(ShardedState {
                hosts: HashMap::new(),
                shards,
                heartbeat_ttl_ms: heartbeat_ttl_ms.max(1),
            }),
        }
    }

    #[must_use]
    pub fn cell_id(&self) -> &str {
        self.cell_id.as_str()
    }

    #[must_use]
    pub fn shard_count(&self) -> u32 {
        self.shard_count
    }

    #[must_use]
    pub fn shard_for(&self, workload_key: &str) -> u32 {
        placement_shard_for_key(self.cell_id.as_str(), self.shard_count, workload_key)
    }

    pub fn register_host(&self, host: HostRecord) -> Result<(), String> {
        if host.host_id.trim().is_empty() || host.max_vms == 0 {
            return Err("host id and positive VM capacity are required".to_string());
        }
        lock(&self.state).hosts.insert(host.host_id.clone(), host);
        Ok(())
    }

    pub fn heartbeat(
        &self,
        host_id: &str,
        cpu_used: u32,
        memory_used_mb: u64,
        active_vms: u32,
        now_ms: i64,
    ) -> Result<(), String> {
        let mut state = lock(&self.state);
        let host = state
            .hosts
            .get_mut(host_id)
            .ok_or_else(|| "unknown host".to_string())?;
        if host.state == HostState::Revoked {
            return Err("revoked host cannot heartbeat".to_string());
        }
        host.cpu_millicores_used = cpu_used;
        host.memory_mb_used = memory_used_mb;
        host.active_vms = active_vms;
        host.last_heartbeat_ms = now_ms;
        if host.state == HostState::Unreachable {
            host.state = HostState::Ready;
        }
        Ok(())
    }

    pub fn set_host_state(&self, host_id: &str, host_state: HostState) -> Result<(), String> {
        let mut state = lock(&self.state);
        let host = state
            .hosts
            .get_mut(host_id)
            .ok_or_else(|| "unknown host".to_string())?;
        host.state = host_state;
        Ok(())
    }

    #[must_use]
    pub fn placement(&self, workload: &WorkloadId) -> Option<VmPlacement> {
        let key = workload.stable_key();
        let shard = self.shard_for(&key) as usize;
        lock(&self.state)
            .shards
            .get(shard)
            .and_then(|entries| entries.get(&key))
            .cloned()
    }

    pub fn place(
        &self,
        workload: WorkloadId,
        preferred_host: Option<&str>,
        required_labels: &[String],
        storage_reference: &str,
        image_version: &str,
        now_ms: i64,
    ) -> Result<PlacementDecision, String> {
        if storage_reference.trim().is_empty() {
            return Err("durable storage reference is required".to_string());
        }
        let key = workload.stable_key();
        let shard = self.shard_for(&key) as usize;
        let mut state = lock(&self.state);
        if let Some(existing) = state
            .shards
            .get(shard)
            .and_then(|entries| entries.get(&key))
            .cloned()
        {
            return Ok(PlacementDecision {
                workload,
                host_id: existing.host_id,
                generation: existing.placement_generation,
                reason: "existing sharded placement retained".to_string(),
            });
        }
        let hosts: Vec<HostRecord> = state.hosts.values().cloned().collect();
        let decision = choose_host(
            &workload,
            &hosts,
            preferred_host,
            required_labels,
            now_ms,
            state.heartbeat_ttl_ms,
        )
        .ok_or_else(|| "no eligible host with available capacity".to_string())?;
        let vm_id = format!("gb-{}", stable_suffix(&key));
        let placement = VmPlacement {
            vm_id,
            workload: workload.clone(),
            host_id: decision.host_id.clone(),
            desired_state: DesiredState::Running,
            observed_state: ObservedState::Starting,
            placement_generation: decision.generation,
            lease_owner: decision.host_id.clone(),
            lease_expiration_ms: now_ms.saturating_add(30_000),
            storage_reference: storage_reference.to_string(),
            image_version: image_version.to_string(),
            last_heartbeat_ms: now_ms,
        };
        if let Some(entries) = state.shards.get_mut(shard) {
            entries.insert(key, placement);
        }
        if let Some(host) = state.hosts.get_mut(&decision.host_id) {
            host.active_vms = host.active_vms.saturating_add(1);
        }
        Ok(decision)
    }

    pub fn move_workload(
        &self,
        workload: &WorkloadId,
        new_host: &str,
        now_ms: i64,
        lease_ttl_ms: i64,
    ) -> Result<VmPlacement, String> {
        let key = workload.stable_key();
        let shard = self.shard_for(&key) as usize;
        let mut state = lock(&self.state);
        let target = state
            .hosts
            .get(new_host)
            .cloned()
            .ok_or_else(|| "target host is not registered".to_string())?;
        if target.state != HostState::Ready {
            return Err("target host is not ready".to_string());
        }
        let old_host = {
            let placement = state
                .shards
                .get_mut(shard)
                .and_then(|entries| entries.get_mut(&key))
                .ok_or_else(|| "unknown workload placement".to_string())?;
            let old_host = placement.host_id.clone();
            placement.move_to(new_host, now_ms.saturating_add(lease_ttl_ms.max(1)), now_ms)?;
            old_host
        };
        let moved = state
            .shards
            .get(shard)
            .and_then(|entries| entries.get(&key))
            .cloned()
            .ok_or_else(|| "placement disappeared after move".to_string())?;
        if let Some(host) = state.hosts.get_mut(&old_host) {
            host.active_vms = host.active_vms.saturating_sub(1);
        }
        if let Some(host) = state.hosts.get_mut(new_host) {
            host.active_vms = host.active_vms.saturating_add(1);
        }
        Ok(moved)
    }

    pub fn authorize_command(
        &self,
        workload: &WorkloadId,
        host_id: &str,
        generation: u64,
        now_ms: i64,
    ) -> Result<(), String> {
        let key = workload.stable_key();
        let shard = self.shard_for(&key) as usize;
        let state = lock(&self.state);
        let placement = state
            .shards
            .get(shard)
            .and_then(|entries| entries.get(&key))
            .ok_or_else(|| "unknown workload".to_string())?;
        if placement.accepts_command(host_id, generation, now_ms) {
            Ok(())
        } else {
            Err("stale host or generation fence".to_string())
        }
    }

    pub fn recover_expired_hosts(&self, now_ms: i64) -> usize {
        let mut state = lock(&self.state);
        let heartbeat_ttl = state.heartbeat_ttl_ms;
        let expired_hosts: Vec<String> = state
            .hosts
            .values()
            .filter(|host| {
                host.state != HostState::Draining
                    && now_ms.saturating_sub(host.last_heartbeat_ms) > heartbeat_ttl
            })
            .map(|host| host.host_id.clone())
            .collect();
        let mut moved = 0;
        for old_host in expired_hosts {
            let mut workloads: Vec<(usize, String, WorkloadId)> = Vec::new();
            for (shard_index, shard) in state.shards.iter().enumerate() {
                for (key, placement) in shard {
                    if placement.host_id == old_host {
                        workloads.push((shard_index, key.clone(), placement.workload.clone()));
                    }
                }
            }
            for (shard_index, key, workload) in workloads {
                let hosts: Vec<HostRecord> = state
                    .hosts
                    .values()
                    .filter(|host| host.host_id != old_host)
                    .cloned()
                    .collect();
                let candidate = choose_host(
                    &workload,
                    &hosts,
                    None,
                    &[],
                    now_ms,
                    heartbeat_ttl,
                );
                if let Some(decision) = candidate {
                    let changed = state
                        .shards
                        .get_mut(shard_index)
                        .and_then(|entries| entries.get_mut(&key))
                        .map(|placement| {
                            placement
                                .move_to(
                                    &decision.host_id,
                                    now_ms.saturating_add(30_000),
                                    now_ms,
                                )
                                .is_ok()
                        })
                        .unwrap_or(false);
                    if changed {
                        moved += 1;
                        if let Some(host) = state.hosts.get_mut(&old_host) {
                            host.active_vms = host.active_vms.saturating_sub(1);
                        }
                        if let Some(host) = state.hosts.get_mut(&decision.host_id) {
                            host.active_vms = host.active_vms.saturating_add(1);
                        }
                    }
                }
            }
            if let Some(host) = state.hosts.get_mut(&old_host) {
                host.state = HostState::Unreachable;
            }
        }
        moved
    }

    #[must_use]
    pub fn draining_hosts(&self) -> Vec<String> {
        let state = lock(&self.state);
        let mut hosts: Vec<String> = state
            .hosts
            .values()
            .filter(|host| host.state == HostState::Draining)
            .map(|host| host.host_id.clone())
            .collect();
        hosts.sort();
        hosts
    }

    #[must_use]
    pub fn shard_placement_counts(&self) -> Vec<usize> {
        lock(&self.state)
            .shards
            .iter()
            .map(HashMap::len)
            .collect()
    }
}

fn stable_suffix(value: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in value.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(id: &str, max_vms: u32, last: i64) -> HostRecord {
        HostRecord {
            host_id: id.to_string(),
            address: format!("{id}.cell.example"),
            state: HostState::Ready,
            cpu_millicores_total: 64_000,
            cpu_millicores_used: 0,
            memory_mb_total: 262_144,
            memory_mb_used: 0,
            disk_mb_total: 2_000_000,
            disk_mb_used: 0,
            active_vms: 0,
            max_vms,
            labels: vec!["incus".to_string()],
            version: "7.1.3".to_string(),
            last_heartbeat_ms: last,
            reserved_headroom_percent: 10,
        }
    }

    #[test]
    fn high_density_placements_spread_across_cell_shards_and_fence_failover() {
        let store = ShardedPlacementStore::new("cell-a", 16, 5_000);
        store
            .register_host(host("host-a", 1_000, 1_000))
            .unwrap_or_else(|error| panic!("{error}"));
        store
            .register_host(host("host-b", 1_000, 1_000))
            .unwrap_or_else(|error| panic!("{error}"));
        for index in 0..128 {
            let workload = WorkloadId::project(format!("project-{index}"), "production");
            store
                .place(
                    workload,
                    None,
                    &["incus".to_string()],
                    "gbdrive://cell-a/ws",
                    "incus:7.1.3",
                    1_100,
                )
                .unwrap_or_else(|error| panic!("{error}"));
        }
        let counts = store.shard_placement_counts();
        assert_eq!(counts.iter().sum::<usize>(), 128);
        assert!(counts.iter().filter(|count| **count > 0).count() > 1);

        let workload = WorkloadId::project("project-0", "production");
        let placed = store
            .placement(&workload)
            .unwrap_or_else(|| panic!("missing placement"));
        let new_host = if placed.host_id == "host-a" {
            "host-b"
        } else {
            "host-a"
        };
        let moved = store
            .move_workload(&workload, new_host, 2_000, 10_000)
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(moved.placement_generation, placed.placement_generation + 1);
        assert!(store
            .authorize_command(&workload, &placed.host_id, placed.placement_generation, 2_100)
            .is_err());
        assert!(store
            .authorize_command(
                &workload,
                new_host,
                moved.placement_generation,
                2_100
            )
            .is_ok());

        // Host loss recovers remaining workloads without touching old fences.
        store
            .heartbeat(new_host, 0, 0, 0, 19_000)
            .unwrap_or_else(|error| panic!("{error}"));
        let lost = store.recover_expired_hosts(20_000);
        assert!(lost >= 1);
    }
}
