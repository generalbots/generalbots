//! Cluster machine enrollment and Cloud infrastructure contracts (#4572).

use crate::roles::ExecutionRole;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActorKind {
    PlatformOperator,
    OrganizationAdmin,
    ReadOnly,
    User,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClusterActor {
    pub actor_id: String,
    pub tenant_id: String,
    pub kind: ActorKind,
}

impl ClusterActor {
    #[must_use]
    pub fn can_manage_infrastructure(&self) -> bool {
        matches!(self.kind, ActorKind::PlatformOperator | ActorKind::OrganizationAdmin)
    }

    #[must_use]
    pub fn can_mutate_assignment(&self) -> bool {
        self.can_manage_infrastructure()
    }

    #[must_use]
    pub fn can_view_machine(&self, machine_org: &str) -> bool {
        self.kind == ActorKind::PlatformOperator || self.tenant_id.as_str() == machine_org
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MachineState {
    Enrolling,
    Ready,
    Draining,
    Maintenance,
    Stale,
    Revoked,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceAssignment {
    pub role: ExecutionRole,
    pub desired_replicas: u32,
    pub observed_replicas: u32,
    pub state: MachineState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineRecord {
    pub machine_id: String,
    pub organization_id: String,
    pub name: String,
    pub state: MachineState,
    pub address: String,
    pub software_version: String,
    pub capabilities: Vec<String>,
    pub labels: Vec<String>,
    pub cpu_millicores: u32,
    pub memory_mb: u64,
    pub disk_mb: u64,
    pub roles: Vec<ServiceAssignment>,
    pub last_heartbeat_ms: i64,
    pub enrollment_generation: u64,
    pub drain: bool,
}

impl MachineRecord {
    #[must_use]
    pub fn heartbeat_fresh(&self, now_ms: i64, ttl_ms: i64) -> bool {
        now_ms.saturating_sub(self.last_heartbeat_ms) <= ttl_ms
    }

    /// Stale, rejected-version or failed-transition machines never appear green.
    #[must_use]
    pub fn effective_state(&self, now_ms: i64, ttl_ms: i64, required_version: &str) -> MachineState {
        if self.state == MachineState::Revoked {
            return MachineState::Revoked;
        }
        if !self.heartbeat_fresh(now_ms, ttl_ms) {
            return MachineState::Stale;
        }
        if self.software_version.as_str() != required_version {
            return MachineState::Unavailable;
        }
        if self.drain {
            return MachineState::Draining;
        }
        self.state
    }

    #[must_use]
    pub fn compatible_with(&self, required_capability: &str) -> bool {
        self.state == MachineState::Ready
            && !self.drain
            && self
                .capabilities
                .iter()
                .any(|capability| capability.as_str() == required_capability)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnrollmentToken {
    pub token_id: String,
    pub organization_id: String,
    pub expires_at_ms: i64,
    pub used_at_ms: Option<i64>,
    pub revoked: bool,
}

impl EnrollmentToken {
    #[must_use]
    pub fn usable(&self, now_ms: i64) -> bool {
        !self.revoked && self.used_at_ms.is_none() && now_ms < self.expires_at_ms
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClusterAuditEntry {
    pub audit_id: String,
    pub actor_id: String,
    pub tenant_id: String,
    pub action: String,
    pub machine_id: String,
    pub generation: u64,
    pub at_ms: i64,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssignmentChangePreview {
    pub machine_id: String,
    pub role: ExecutionRole,
    pub desired_replicas: u32,
    pub affected_workloads: u32,
    pub minimum_capacity_ok: bool,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClusterSummary {
    pub machines_total: usize,
    pub machines_ready: usize,
    pub machines_stale: usize,
    pub draining: usize,
    pub roles: Vec<(String, u32)>,
    pub total_cpu_millicores: u32,
    pub total_memory_mb: u64,
    pub queued_jobs: u64,
    pub oldest_wait_ms: u64,
}

/// Pure summary used by the Cloud → Infrastructure page/API.
#[must_use]
pub fn summarize(
    machines: &[MachineRecord],
    required_version: &str,
    now_ms: i64,
    ttl_ms: i64,
    queued_jobs: u64,
    oldest_wait_ms: u64,
) -> ClusterSummary {
    let mut ready = 0;
    let mut stale = 0;
    let mut draining = 0;
    for machine in machines {
        match machine.effective_state(now_ms, ttl_ms, required_version) {
            MachineState::Ready => ready += 1,
            MachineState::Stale => stale += 1,
            MachineState::Draining => draining += 1,
            _ => {}
        }
    }
    let mut role_counts = std::collections::BTreeMap::<String, u32>::new();
    for machine in machines {
        for assignment in &machine.roles {
            if assignment.state != MachineState::Revoked {
                *role_counts.entry(assignment.role.as_str().to_string()).or_insert(0) +=
                    assignment.observed_replicas.max(if assignment.desired_replicas > 0 { 1 } else { 0 });
            }
        }
    }
    ClusterSummary {
        machines_total: machines.len(),
        machines_ready: ready,
        machines_stale: stale,
        draining,
        roles: role_counts.into_iter().collect(),
        total_cpu_millicores: machines.iter().map(|m| m.cpu_millicores).sum(),
        total_memory_mb: machines.iter().map(|m| m.memory_mb).sum(),
        queued_jobs,
        oldest_wait_ms,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_and_wrong_version_machines_are_not_green() {
        let mut machine = MachineRecord {
            machine_id: "m1".to_string(),
            organization_id: "org-1".to_string(),
            name: "GB-03".to_string(),
            state: MachineState::Ready,
            address: "gb-03.internal".to_string(),
            software_version: "7.1.3".to_string(),
            capabilities: vec!["office".to_string()],
            labels: vec!["office".to_string()],
            cpu_millicores: 4_000,
            memory_mb: 8_192,
            disk_mb: 100_000,
            roles: vec![],
            last_heartbeat_ms: 1_000,
            enrollment_generation: 1,
            drain: false,
        };
        assert_eq!(machine.effective_state(2_000, 5_000, "7.1.3"), MachineState::Ready);
        assert_eq!(machine.effective_state(9_000, 5_000, "7.1.3"), MachineState::Stale);
        machine.last_heartbeat_ms = 2_000;
        assert_eq!(machine.effective_state(2_100, 5_000, "8.0.0"), MachineState::Unavailable);
    }

    #[test]
    fn authorization_and_enrollment_token_rules() {
        let admin = ClusterActor {
            actor_id: "a".to_string(),
            tenant_id: "org-1".to_string(),
            kind: ActorKind::OrganizationAdmin,
        };
        let other = ClusterActor {
            actor_id: "b".to_string(),
            tenant_id: "org-2".to_string(),
            kind: ActorKind::OrganizationAdmin,
        };
        let reader = ClusterActor {
            actor_id: "r".to_string(),
            tenant_id: "org-1".to_string(),
            kind: ActorKind::ReadOnly,
        };
        assert!(admin.can_mutate_assignment());
        assert!(!reader.can_mutate_assignment());
        assert!(admin.can_view_machine("org-1"));
        assert!(!other.can_view_machine("org-1"));
        let token = EnrollmentToken {
            token_id: "tok".to_string(),
            organization_id: "org-1".to_string(),
            expires_at_ms: 10_000,
            used_at_ms: None,
            revoked: false,
        };
        assert!(token.usable(9_999));
        assert!(!token.usable(10_000));
    }
}
