//! Fenced VM placement and host registry adapter (#4563/#4564).

use std::collections::HashMap;
use std::sync::Mutex;

use botcontracts::placement::{
    choose_host, DesiredState, HostRecord, HostState, ObservedState, PlacementDecision, VmPlacement,
    WorkloadId,
};

use crate::lock;

struct State {
    hosts: HashMap<String, HostRecord>,
    placements: HashMap<String, VmPlacement>,
    heartbeat_ttl_ms: i64,
}

pub struct PlacementStore {
    state: Mutex<State>,
}

impl PlacementStore {
    #[must_use]
    pub fn new(heartbeat_ttl_ms: i64) -> Self {
        Self {
            state: Mutex::new(State {
                hosts: HashMap::new(),
                placements: HashMap::new(),
                heartbeat_ttl_ms: heartbeat_ttl_ms.max(1),
            }),
        }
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
        observed_cpu_millicores_used: u32,
        observed_memory_mb_used: u64,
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
        host.cpu_millicores_used = observed_cpu_millicores_used;
        host.memory_mb_used = observed_memory_mb_used;
        host.active_vms = active_vms;
        host.last_heartbeat_ms = now_ms;
        if host.state == HostState::Unreachable {
            host.state = HostState::Ready;
        }
        Ok(())
    }

    pub fn set_host_state(&self, host_id: &str, state: HostState) -> Result<(), String> {
        let mut guard = lock(&self.state);
        let host = guard
            .hosts
            .get_mut(host_id)
            .ok_or_else(|| "unknown host".to_string())?;
        host.state = state;
        Ok(())
    }

    /// Place a workload on a compatible healthy host. Existing placements keep
    /// their host unless explicitly moved; website project kinds are not VM
    /// workloads and are rejected by callers before reaching this method.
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
        let mut state = lock(&self.state);
        let key = workload.stable_key();
        if let Some(existing) = state.placements.get(&key).cloned() {
            return Ok(PlacementDecision {
                workload,
                host_id: existing.host_id,
                generation: existing.placement_generation,
                reason: "existing placement retained".to_string(),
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
        state.placements.insert(
            key,
            VmPlacement {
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
            },
        );
        if let Some(host) = state.hosts.get_mut(&decision.host_id) {
            host.active_vms = host.active_vms.saturating_add(1);
        }
        Ok(decision)
    }

    #[must_use]
    pub fn placement(&self, workload: &WorkloadId) -> Option<VmPlacement> {
        lock(&self.state)
            .placements
            .get(&workload.stable_key())
            .cloned()
    }

    /// Failover/drain move increments the placement generation and binds the
    /// lease to the new owner. Durable storage reference is mandatory.
    pub fn move_workload(
        &self,
        workload: &WorkloadId,
        new_host: &str,
        now_ms: i64,
        lease_ttl_ms: i64,
    ) -> Result<VmPlacement, String> {
        let mut state = lock(&self.state);
        let now_host = state
            .hosts
            .get(new_host)
            .cloned()
            .ok_or_else(|| "target host is not registered".to_string())?;
        if now_host.state != HostState::Ready {
            return Err("target host is not ready".to_string());
        }
        let placement = state
            .placements
            .get_mut(&workload.stable_key())
            .ok_or_else(|| "unknown workload placement".to_string())?;
        let old_host = placement.host_id.clone();
        placement.move_to(new_host, now_ms.saturating_add(lease_ttl_ms.max(1)), now_ms)?;
        let moved = placement.clone();
        if let Some(host) = state.hosts.get_mut(&old_host) {
            host.active_vms = host.active_vms.saturating_sub(1);
        }
        if let Some(host) = state.hosts.get_mut(new_host) {
            host.active_vms = host.active_vms.saturating_add(1);
        }
        Ok(moved)
    }

    /// Host command authorization: stale host or generation is rejected.
    pub fn authorize_command(
        &self,
        workload: &WorkloadId,
        host_id: &str,
        generation: u64,
        now_ms: i64,
    ) -> Result<(), String> {
        let state = lock(&self.state);
        let placement = state
            .placements
            .get(&workload.stable_key())
            .ok_or_else(|| "unknown workload".to_string())?;
        if placement.accepts_command(host_id, generation, now_ms) {
            Ok(())
        } else {
            Err("stale host or generation fence".to_string())
        }
    }

    /// Expire unreachable host leases and move movable workloads to healthy
    /// hosts. Returns the number of workloads moved.
    pub fn recover_expired_hosts(&self, now_ms: i64) -> usize {
        let expired_hosts: Vec<String> = {
            let state = lock(&self.state);
            state
                .hosts
                .values()
                .filter(|host| {
                    host.state != HostState::Draining
                        && now_ms.saturating_sub(host.last_heartbeat_ms) > state.heartbeat_ttl_ms
                })
                .map(|host| host.host_id.clone())
                .collect()
        };
        let mut moved = 0;
        for old_host in expired_hosts {
            let workloads: Vec<WorkloadId> = {
                let state = lock(&self.state);
                state
                    .placements
                    .values()
                    .filter(|placement| placement.host_id == old_host)
                    .map(|placement| placement.workload.clone())
                    .collect()
            };
            for workload in workloads {
                let candidate = {
                    let state = lock(&self.state);
                    let hosts: Vec<HostRecord> = state
                        .hosts
                        .values()
                        .filter(|host| host.host_id != old_host)
                        .cloned()
                        .collect();
                    choose_host(
                        &workload,
                        &hosts,
                        None,
                        &[],
                        now_ms,
                        state.heartbeat_ttl_ms,
                    )
                };
                if let Some(decision) = candidate {
                    if self
                        .move_workload(&workload, &decision.host_id, now_ms, 30_000)
                        .is_ok()
                    {
                        moved += 1;
                    }
                }
            }
            let mut guard = lock(&self.state);
            if let Some(host) = guard.hosts.get_mut(&old_host) {
                host.state = HostState::Unreachable;
            }
        }
        moved
    }

    #[must_use]
    pub fn draining_hosts(&self) -> Vec<String> {
        lock(&self.state)
            .hosts
            .values()
            .filter(|host| host.state == HostState::Draining)
            .map(|host| host.host_id.clone())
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

    fn host(id: &str, heartbeat: i64) -> HostRecord {
        HostRecord {
            host_id: id.to_string(),
            address: format!("{id}.internal"),
            state: HostState::Ready,
            cpu_millicores_total: 4_000,
            cpu_millicores_used: 500,
            memory_mb_total: 8_192,
            memory_mb_used: 1_024,
            disk_mb_total: 200_000,
            disk_mb_used: 10_000,
            active_vms: 0,
            max_vms: 4,
            labels: vec!["incus".to_string()],
            version: "7.1.3".to_string(),
            last_heartbeat_ms: heartbeat,
            reserved_headroom_percent: 10,
        }
    }

    #[test]
    fn placement_drain_and_stale_host_fence() {
        let store = PlacementStore::new(1_000);
        store.register_host(host("host-a", 100)).unwrap_or_else(|e| panic!("{e}"));
        store.register_host(host("host-b", 100)).unwrap_or_else(|e| panic!("{e}"));
        let workload = WorkloadId::project("p1", "prod");
        let decision = store
            .place(workload.clone(), Some("host-a"), &["incus".into()], "gbdrive://ws/p1", "v1", 100)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(decision.host_id, "host-a");
        assert!(store.authorize_command(&workload, "host-a", 1, 200).is_ok());
        store
            .set_host_state("host-a", HostState::Draining)
            .unwrap_or_else(|e| panic!("{e}"));
        let moved = store
            .move_workload(&workload, "host-b", 300, 1_000)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(moved.placement_generation, 2);
        assert!(store.authorize_command(&workload, "host-a", 1, 400).is_err());
        assert!(store.authorize_command(&workload, "host-b", 2, 400).is_ok());
    }

    #[test]
    fn host_loss_moves_workload_and_requires_storage_reference() {
        let store = PlacementStore::new(100);
        store.register_host(host("host-a", 10)).unwrap_or_else(|e| panic!("{e}"));
        store.register_host(host("host-b", 10)).unwrap_or_else(|e| panic!("{e}"));
        let workload = WorkloadId::agent_home("user-1");
        assert!(store
            .place(workload.clone(), None, &["incus".into()], "", "v1", 10)
            .is_err());
        store
            .place(workload.clone(), Some("host-a"), &["incus".into()], "gbdrive://ws/u1", "v1", 10)
            .unwrap_or_else(|e| panic!("{e}"));
        let moved = store.recover_expired_hosts(500);
        assert_eq!(moved, 1);
        let placement = store.placement(&workload).unwrap_or_else(|| panic!("missing"));
        assert_eq!(placement.placement_generation, 2);
        assert_ne!(placement.host_id, "host-a");
    }
}
