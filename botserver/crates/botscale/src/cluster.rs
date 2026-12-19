//! Cloud infrastructure machine enrollment and assignment adapter (#4572).

use std::collections::HashMap;
use std::sync::Mutex;

use botcontracts::cluster::{
    summarize, AssignmentChangePreview, ClusterAuditEntry, ClusterActor, ClusterSummary,
    EnrollmentToken, MachineRecord, MachineState, ServiceAssignment,
};
use botcontracts::roles::ExecutionRole;

use crate::lock;

struct State {
    machines: HashMap<String, MachineRecord>,
    tokens: HashMap<String, EnrollmentToken>,
    audits: Vec<ClusterAuditEntry>,
    audit_counter: u64,
}

pub struct ClusterManager {
    state: Mutex<State>,
    required_version: String,
    heartbeat_ttl_ms: i64,
}

impl ClusterManager {
    #[must_use]
    pub fn new(required_version: impl Into<String>, heartbeat_ttl_ms: i64) -> Self {
        Self {
            state: Mutex::new(State {
                machines: HashMap::new(),
                tokens: HashMap::new(),
                audits: Vec::new(),
                audit_counter: 0,
            }),
            required_version: required_version.into(),
            heartbeat_ttl_ms: heartbeat_ttl_ms.max(1),
        }
    }

    pub fn issue_enrollment_token(
        &self,
        actor: &ClusterActor,
        token_id: &str,
        organization_id: &str,
        expires_at_ms: i64,
    ) -> Result<(), String> {
        if !actor.can_manage_infrastructure() {
            return Err("forbidden: infrastructure management requires operator role".to_string());
        }
        if actor.tenant_id.as_str() != organization_id && actor.kind != botcontracts::cluster::ActorKind::PlatformOperator {
            return Err("forbidden: cross-tenant enrollment token".to_string());
        }
        if token_id.trim().is_empty() {
            return Err("token id is required".to_string());
        }
        lock(&self.state).tokens.insert(
            token_id.to_string(),
            EnrollmentToken {
                token_id: token_id.to_string(),
                organization_id: organization_id.to_string(),
                expires_at_ms,
                used_at_ms: None,
                revoked: false,
            },
        );
        Ok(())
    }

    /// Consume a short-lived single-use enrollment authorization and create a
    /// machine record. The returned record never contains the token secret.
    pub fn enroll_machine(
        &self,
        token_id: &str,
        machine_id: &str,
        organization_id: &str,
        name: &str,
        address: &str,
        software_version: &str,
        capabilities: Vec<String>,
        labels: Vec<String>,
        cpu_millicores: u32,
        memory_mb: u64,
        disk_mb: u64,
        now_ms: i64,
    ) -> Result<MachineRecord, String> {
        let mut state = lock(&self.state);
        let token = state
            .tokens
            .get_mut(token_id)
            .ok_or_else(|| "unknown enrollment token".to_string())?;
        if !token.usable(now_ms) {
            return Err("enrollment token expired, revoked or already used".to_string());
        }
        if token.organization_id.as_str() != organization_id {
            return Err("enrollment token belongs to another organization".to_string());
        }
        token.used_at_ms = Some(now_ms);
        let machine = MachineRecord {
            machine_id: machine_id.to_string(),
            organization_id: organization_id.to_string(),
            name: name.to_string(),
            state: MachineState::Ready,
            address: address.to_string(),
            software_version: software_version.to_string(),
            capabilities,
            labels,
            cpu_millicores,
            memory_mb,
            disk_mb,
            roles: Vec::new(),
            last_heartbeat_ms: now_ms,
            enrollment_generation: 1,
            drain: false,
        };
        state.machines.insert(machine_id.to_string(), machine.clone());
        Ok(machine)
    }

    pub fn heartbeat(&self, machine_id: &str, now_ms: i64) -> Result<(), String> {
        let mut state = lock(&self.state);
        let machine = state
            .machines
            .get_mut(machine_id)
            .ok_or_else(|| "unknown machine".to_string())?;
        if machine.state == MachineState::Revoked {
            return Err("revoked machine".to_string());
        }
        machine.last_heartbeat_ms = now_ms;
        if machine.state == MachineState::Stale || machine.state == MachineState::Unavailable {
            machine.state = MachineState::Ready;
        }
        Ok(())
    }

    pub fn preview_assignment(
        &self,
        actor: &ClusterActor,
        machine_id: &str,
        role: ExecutionRole,
        desired_replicas: u32,
        now_ms: i64,
    ) -> Result<AssignmentChangePreview, String> {
        if !actor.can_mutate_assignment() {
            return Err("forbidden: read-only actor cannot change assignments".to_string());
        }
        let state = lock(&self.state);
        let machine = state
            .machines
            .get(machine_id)
            .ok_or_else(|| "unknown machine".to_string())?;
        if !actor.can_view_machine(&machine.organization_id) {
            return Err("forbidden: machine belongs to another tenant".to_string());
        }
        if machine.state == MachineState::Revoked {
            return Err("machine is revoked".to_string());
        }
        let effective = machine.effective_state(now_ms, self.heartbeat_ttl_ms, &self.required_version);
        let minimum_capacity_ok = desired_replicas == 0 || effective == MachineState::Ready;
        let warning = if !minimum_capacity_ok {
            Some(format!("machine is {effective:?}, change will remain pending"))
        } else {
            None
        };
        Ok(AssignmentChangePreview {
            machine_id: machine_id.to_string(),
            role,
            desired_replicas,
            affected_workloads: desired_replicas.saturating_mul(2),
            minimum_capacity_ok,
            warning,
        })
    }

    pub fn apply_assignment(
        &self,
        actor: &ClusterActor,
        machine_id: &str,
        role: ExecutionRole,
        desired_replicas: u32,
        expected_generation: u64,
        now_ms: i64,
    ) -> Result<AssignmentChangePreview, String> {
        let preview = self.preview_assignment(actor, machine_id, role, desired_replicas, now_ms)?;
        let mut state = lock(&self.state);
        let (generation, org) = {
            let machine = state
                .machines
                .get_mut(machine_id)
                .ok_or_else(|| "unknown machine".to_string())?;
            if machine.enrollment_generation != expected_generation {
                return Err("conflict: machine assignment changed; reload and retry".to_string());
            }
            machine.enrollment_generation = machine.enrollment_generation.saturating_add(1);
            let effective = machine.effective_state(now_ms, self.heartbeat_ttl_ms, &self.required_version);
            let assignment = ServiceAssignment {
                role,
                desired_replicas,
                observed_replicas: if effective == MachineState::Ready {
                    desired_replicas
                } else {
                    0
                },
                state: effective,
            };
            if let Some(existing) = machine
                .roles
                .iter_mut()
                .find(|existing| existing.role == role)
            {
                *existing = assignment;
            } else {
                machine.roles.push(assignment);
            }
            (machine.enrollment_generation, machine.organization_id.clone())
        };
        state.audit_counter += 1;
        let audit_id = format!("audit-{}", state.audit_counter);
        state.audits.push(ClusterAuditEntry {
            audit_id,
            actor_id: actor.actor_id.clone(),
            tenant_id: org,
            action: "assignment.update".to_string(),
            machine_id: machine_id.to_string(),
            generation,
            at_ms: now_ms,
            detail: format!("{} => {} replicas", role.as_str(), desired_replicas),
        });
        Ok(preview)
    }

    pub fn set_drain(
        &self,
        actor: &ClusterActor,
        machine_id: &str,
        drain: bool,
        now_ms: i64,
    ) -> Result<(), String> {
        if !actor.can_mutate_assignment() {
            return Err("forbidden".to_string());
        }
        let mut state = lock(&self.state);
        let machine = state
            .machines
            .get_mut(machine_id)
            .ok_or_else(|| "unknown machine".to_string())?;
        if !actor.can_view_machine(&machine.organization_id) {
            return Err("forbidden".to_string());
        }
        machine.drain = drain;
        machine.state = if drain {
            MachineState::Draining
        } else if machine.state == MachineState::Draining {
            MachineState::Ready
        } else {
            machine.state
        };
        let org = machine.organization_id.clone();
        let generation = machine.enrollment_generation;
        state.audit_counter += 1;
        let audit_id = format!("audit-{}", state.audit_counter);
        state.audits.push(ClusterAuditEntry {
            audit_id,
            actor_id: actor.actor_id.clone(),
            tenant_id: org,
            action: if drain { "machine.drain" } else { "machine.rejoin" }.to_string(),
            machine_id: machine_id.to_string(),
            generation,
            at_ms: now_ms,
            detail: String::new(),
        });
        Ok(())
    }

    pub fn revoke_machine(&self, actor: &ClusterActor, machine_id: &str, now_ms: i64) -> Result<(), String> {
        if !actor.can_mutate_assignment() {
            return Err("forbidden".to_string());
        }
        let mut state = lock(&self.state);
        let machine = state
            .machines
            .get_mut(machine_id)
            .ok_or_else(|| "unknown machine".to_string())?;
        if !actor.can_view_machine(&machine.organization_id) {
            return Err("forbidden".to_string());
        }
        machine.state = MachineState::Revoked;
        machine.enrollment_generation = machine.enrollment_generation.saturating_add(1);
        let org = machine.organization_id.clone();
        let generation = machine.enrollment_generation;
        state.audit_counter += 1;
        let audit_id = format!("audit-{}", state.audit_counter);
        state.audits.push(ClusterAuditEntry {
            audit_id,
            actor_id: actor.actor_id.clone(),
            tenant_id: org,
            action: "machine.revoke".to_string(),
            machine_id: machine_id.to_string(),
            generation,
            at_ms: now_ms,
            detail: String::new(),
        });
        Ok(())
    }

    #[must_use]
    pub fn summary(&self, now_ms: i64, queued_jobs: u64, oldest_wait_ms: u64) -> ClusterSummary {
        let state = lock(&self.state);
        let machines: Vec<MachineRecord> = state.machines.values().cloned().collect();
        summarize(
            &machines,
            &self.required_version,
            now_ms,
            self.heartbeat_ttl_ms,
            queued_jobs,
            oldest_wait_ms,
        )
    }

    #[must_use]
    pub fn machine(&self, machine_id: &str) -> Option<MachineRecord> {
        lock(&self.state).machines.get(machine_id).cloned()
    }

    #[must_use]
    pub fn audits(&self) -> Vec<ClusterAuditEntry> {
        lock(&self.state).audits.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use botcontracts::cluster::ActorKind;

    fn admin(tenant: &str) -> ClusterActor {
        ClusterActor {
            actor_id: "admin".to_string(),
            tenant_id: tenant.to_string(),
            kind: ActorKind::OrganizationAdmin,
        }
    }

    #[test]
    fn enrollment_heartbeat_conflict_and_drain() {
        let manager = ClusterManager::new("7.1.3", 1_000);
        let owner = admin("org-1");
        manager
            .issue_enrollment_token(&owner, "tok", "org-1", 500)
            .unwrap_or_else(|e| panic!("{e}"));
        let machine = manager
            .enroll_machine(
                "tok", "m1", "org-1", "GB-03", "gb-03.internal", "7.1.3",
                vec!["office".into()], vec!["office".into()], 4_000, 8_192, 100_000, 100,
            )
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(machine.enrollment_generation, 1);
        manager.apply_assignment(&owner, "m1", ExecutionRole::Office, 2, 1, 200)
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(manager
            .apply_assignment(&owner, "m1", ExecutionRole::Office, 3, 1, 201)
            .is_err());
        manager.set_drain(&owner, "m1", true, 202).unwrap_or_else(|e| panic!("{e}"));
        let summary = manager.summary(300, 1, 50);
        assert_eq!(summary.draining, 1);
        manager.heartbeat("m1", 2_000).unwrap_or_else(|e| panic!("{e}"));
        let _summary = manager.summary(2_100, 1, 50);
        assert_eq!(manager.audits().len(), 2);
    }

    #[test]
    fn wrong_org_and_read_only_actor_are_denied() {
        let manager = ClusterManager::new("7.1.3", 1_000);
        let owner = admin("org-1");
        let other = admin("org-2");
        manager.issue_enrollment_token(&owner, "tok", "org-1", 500).unwrap_or_default();
        let machine = manager
            .enroll_machine(
                "tok", "m1", "org-1", "GB-03", "gb-03.internal", "7.1.3",
                vec![], vec![], 1_000, 1_000, 1_000, 100,
            )
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(machine.organization_id, "org-1");
        let reader = ClusterActor {
            actor_id: "reader".to_string(),
            tenant_id: "org-1".to_string(),
            kind: ActorKind::ReadOnly,
        };
        assert!(manager.apply_assignment(&reader, "m1", ExecutionRole::Office, 1, 1, 200).is_err());
        assert!(manager.preview_assignment(&other, "m1", ExecutionRole::Office, 1, 200).is_err());
    }
}
