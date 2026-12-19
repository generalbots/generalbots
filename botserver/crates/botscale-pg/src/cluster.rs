//! PostgreSQL machine enrollment/assignment adapter (#4572).

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Bool, Integer, Nullable, Text};

use botcontracts::cluster::{
    summarize, AssignmentChangePreview, ClusterActor, ClusterSummary, MachineRecord, MachineState,
    ServiceAssignment,
};
use botcontracts::roles::ExecutionRole;

use crate::{pool_get, PgPool};

#[derive(QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct MachineRow {
    #[diesel(sql_type = Text)]
    machine_id: String,
    #[diesel(sql_type = Text)]
    organization_id: String,
    #[diesel(sql_type = Text)]
    name: String,
    #[diesel(sql_type = Text)]
    state: String,
    #[diesel(sql_type = Text)]
    address: String,
    #[diesel(sql_type = Text)]
    software_version: String,
    #[diesel(sql_type = Text)]
    capabilities: String,
    #[diesel(sql_type = Text)]
    labels: String,
    #[diesel(sql_type = Integer)]
    cpu_millicores: i32,
    #[diesel(sql_type = BigInt)]
    memory_mb: i64,
    #[diesel(sql_type = BigInt)]
    disk_mb: i64,
    #[diesel(sql_type = BigInt)]
    enrollment_generation: i64,
    #[diesel(sql_type = Bool)]
    drain: bool,
    #[diesel(sql_type = BigInt)]
    last_heartbeat_ms: i64,
}

#[derive(QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct AssignmentRow {
    #[diesel(sql_type = Text)]
    role: String,
    #[diesel(sql_type = Integer)]
    desired_replicas: i32,
    #[diesel(sql_type = Integer)]
    observed_replicas: i32,
    #[diesel(sql_type = Text)]
    state: String,
}

#[derive(QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct QueueRow {
    #[diesel(sql_type = BigInt)]
    queued: i64,
    #[diesel(sql_type = BigInt)]
    oldest_age_ms: i64,
}

fn parse_machine_state(value: &str) -> MachineState {
    match value {
        "ready" => MachineState::Ready,
        "draining" => MachineState::Draining,
        "maintenance" => MachineState::Maintenance,
        "stale" => MachineState::Stale,
        "revoked" => MachineState::Revoked,
        "unavailable" => MachineState::Unavailable,
        _ => MachineState::Enrolling,
    }
}

fn machine_state_text(state: MachineState) -> &'static str {
    match state {
        MachineState::Enrolling => "enrolling",
        MachineState::Ready => "ready",
        MachineState::Draining => "draining",
        MachineState::Maintenance => "maintenance",
        MachineState::Stale => "stale",
        MachineState::Revoked => "revoked",
        MachineState::Unavailable => "unavailable",
    }
}

impl MachineRow {
    fn into_machine(self) -> MachineRecord {
        MachineRecord {
            machine_id: self.machine_id,
            organization_id: self.organization_id,
            name: self.name,
            state: parse_machine_state(&self.state),
            address: self.address,
            software_version: self.software_version,
            capabilities: serde_json::from_str(&self.capabilities).unwrap_or_default(),
            labels: serde_json::from_str(&self.labels).unwrap_or_default(),
            cpu_millicores: u32::try_from(self.cpu_millicores).unwrap_or(0),
            memory_mb: u64::try_from(self.memory_mb).unwrap_or(0),
            disk_mb: u64::try_from(self.disk_mb).unwrap_or(0),
            roles: Vec::new(),
            last_heartbeat_ms: self.last_heartbeat_ms,
            enrollment_generation: u64::try_from(self.enrollment_generation).unwrap_or(1),
            drain: self.drain,
        }
    }
}

#[derive(QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct TokenRow {
    #[diesel(sql_type = Text)]
    token_hash: String,
}

const MACHINE_COLUMNS: &str = "machine_id, organization_id, name, state, address, \
     software_version, capabilities::text AS capabilities, labels::text AS labels, \
     cpu_millicores, memory_mb, disk_mb, enrollment_generation, drain, last_heartbeat_ms";

#[derive(Clone)]
pub struct PgClusterStore {
    pool: PgPool,
    required_version: String,
    heartbeat_ttl_ms: i64,
}

impl PgClusterStore {
    #[must_use]
    pub fn new(pool: PgPool, required_version: impl Into<String>, heartbeat_ttl_ms: i64) -> Self {
        Self {
            pool,
            required_version: required_version.into(),
            heartbeat_ttl_ms: heartbeat_ttl_ms.max(1),
        }
    }

    pub fn issue_enrollment_token(
        &self,
        actor: &ClusterActor,
        token_hash: &str,
        organization_id: &str,
        expires_at_ms: i64,
        now_ms: i64,
    ) -> Result<(), String> {
        if !actor.can_manage_infrastructure() {
            return Err("forbidden: operator role required".to_string());
        }
        if actor.tenant_id.as_str() != organization_id
            && actor.kind != botcontracts::cluster::ActorKind::PlatformOperator
        {
            return Err("forbidden: cross-tenant enrollment token".to_string());
        }
        let mut conn = pool_get(&self.pool)?;
        diesel::sql_query(
            "INSERT INTO scale_enrollment_tokens \
             (token_hash, organization_id, expires_at_ms, created_by, created_at_ms) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind::<Text, _>(token_hash)
        .bind::<Text, _>(organization_id)
        .bind::<BigInt, _>(expires_at_ms)
        .bind::<Text, _>(&actor.actor_id)
        .bind::<BigInt, _>(now_ms)
        .execute(&mut conn)
        .map(|_| ())
        .map_err(|error| format!("scale enrollment token failed: {error}"))
    }

    pub fn enroll_machine(
        &self,
        token_hash: &str,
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
        let mut conn = pool_get(&self.pool)?;
        let consumed = diesel::sql_query(
            "UPDATE scale_enrollment_tokens SET used_at_ms = $2 \
             WHERE token_hash = $1 AND revoked = FALSE AND used_at_ms IS NULL \
               AND expires_at_ms > $2 AND organization_id = $3 \
             RETURNING token_hash",
        )
        .bind::<Text, _>(token_hash)
        .bind::<BigInt, _>(now_ms)
        .bind::<Text, _>(organization_id)
        .get_result::<TokenRow>(&mut conn);
        match consumed {
            Ok(row) if row.token_hash == token_hash => {}
            Ok(_) => return Err("enrollment token mismatch".to_string()),
            Err(diesel::result::Error::NotFound) => {
                return Err("enrollment token expired, revoked, used or wrong tenant".to_string());
            }
            Err(error) => {
                return Err(format!("scale enrollment token consume failed: {error}"));
            }
        }
        let capabilities_json = serde_json::to_string(&capabilities)
            .map_err(|error| format!("machine capabilities json: {error}"))?;
        let labels_json =
            serde_json::to_string(&labels).map_err(|error| format!("machine labels json: {error}"))?;
        diesel::sql_query(
            "INSERT INTO scale_machines \
             (machine_id, organization_id, name, state, address, software_version, \
              capabilities, labels, cpu_millicores, memory_mb, disk_mb, \
              enrollment_generation, drain, last_heartbeat_ms) \
             VALUES ($1, $2, $3, 'ready', $4, $5, $6::jsonb, $7::jsonb, $8, $9, $10, 1, FALSE, $11)",
        )
        .bind::<Text, _>(machine_id)
        .bind::<Text, _>(organization_id)
        .bind::<Text, _>(name)
        .bind::<Text, _>(address)
        .bind::<Text, _>(software_version)
        .bind::<Text, _>(capabilities_json)
        .bind::<Text, _>(labels_json)
        .bind::<Integer, _>(i32::try_from(cpu_millicores).unwrap_or(0))
        .bind::<BigInt, _>(i64::try_from(memory_mb).unwrap_or(0))
        .bind::<BigInt, _>(i64::try_from(disk_mb).unwrap_or(0))
        .bind::<BigInt, _>(now_ms)
        .execute(&mut conn)
        .map_err(|error| format!("scale machine enroll failed: {error}"))?;
        self.machine(machine_id)?
            .ok_or_else(|| "enrolled machine disappeared".to_string())
    }

    pub fn machine(&self, machine_id: &str) -> Result<Option<MachineRecord>, String> {
        let mut conn = pool_get(&self.pool)?;
        let row = diesel::sql_query(format!(
            "SELECT {MACHINE_COLUMNS} FROM scale_machines WHERE machine_id = $1"
        ))
        .bind::<Text, _>(machine_id)
        .get_result::<MachineRow>(&mut conn);
        match row {
            Ok(row) => {
                let mut machine = row.into_machine();
                machine.roles = self.assignments(&mut conn, &machine.machine_id)?;
                Ok(Some(machine))
            }
            Err(diesel::result::Error::NotFound) => Ok(None),
            Err(error) => Err(format!("scale machine lookup failed: {error}")),
        }
    }

    fn assignments(
        &self,
        conn: &mut PgConnection,
        machine_id: &str,
    ) -> Result<Vec<ServiceAssignment>, String> {
        let rows = diesel::sql_query(
            "SELECT role, desired_replicas, observed_replicas, state \
             FROM scale_assignments WHERE machine_id = $1 ORDER BY role",
        )
        .bind::<Text, _>(machine_id)
        .load::<AssignmentRow>(conn)
        .map_err(|error| format!("scale assignments lookup failed: {error}"))?;
        Ok(rows
            .into_iter()
            .map(|row| ServiceAssignment {
                role: row.role.parse::<ExecutionRole>().unwrap_or(ExecutionRole::All),
                desired_replicas: u32::try_from(row.desired_replicas).unwrap_or(0),
                observed_replicas: u32::try_from(row.observed_replicas).unwrap_or(0),
                state: parse_machine_state(&row.state),
            })
            .collect())
    }

    pub fn machines(&self) -> Result<Vec<MachineRecord>, String> {
        let mut conn = pool_get(&self.pool)?;
        let rows = diesel::sql_query(format!(
            "SELECT {MACHINE_COLUMNS} FROM scale_machines ORDER BY machine_id"
        ))
        .load::<MachineRow>(&mut conn)
        .map_err(|error| format!("scale machine list failed: {error}"))?;
        let mut machines = Vec::with_capacity(rows.len());
        for row in rows {
            let mut machine = row.into_machine();
            machine.roles = self.assignments(&mut conn, &machine.machine_id)?;
            machines.push(machine);
        }
        Ok(machines)
    }

    pub fn heartbeat(&self, machine_id: &str, now_ms: i64) -> Result<(), String> {
        let mut conn = pool_get(&self.pool)?;
        let updated = diesel::sql_query(
            "UPDATE scale_machines SET last_heartbeat_ms = $2, \
               state = CASE WHEN state IN ('stale', 'unavailable') AND drain = FALSE \
                            THEN 'ready' ELSE state END \
             WHERE machine_id = $1 AND state <> 'revoked'",
        )
        .bind::<Text, _>(machine_id)
        .bind::<BigInt, _>(now_ms)
        .execute(&mut conn)
        .map_err(|error| format!("scale machine heartbeat failed: {error}"))?;
        if updated == 1 {
            Ok(())
        } else {
            Err("unknown or revoked machine".to_string())
        }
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
        if !actor.can_mutate_assignment() {
            return Err("forbidden: read-only actor".to_string());
        }
        let machine = self
            .machine(machine_id)?
            .ok_or_else(|| "unknown machine".to_string())?;
        if !actor.can_view_machine(&machine.organization_id) {
            return Err("forbidden: cross-tenant machine".to_string());
        }
        if machine.enrollment_generation != expected_generation {
            return Err("conflict: stale machine generation".to_string());
        }
        let mut conn = pool_get(&self.pool)?;
        let effective = machine.effective_state(
            now_ms,
            self.heartbeat_ttl_ms,
            &self.required_version,
        );
        diesel::sql_query(
            "INSERT INTO scale_assignments \
             (machine_id, role, desired_replicas, observed_replicas, state, assignment_generation) \
             VALUES ($1, $2, $3, $4, $5, $6) \
             ON CONFLICT (machine_id, role) DO UPDATE SET \
               desired_replicas = EXCLUDED.desired_replicas, \
               observed_replicas = EXCLUDED.observed_replicas, \
               state = EXCLUDED.state, \
               assignment_generation = EXCLUDED.assignment_generation",
        )
        .bind::<Text, _>(machine_id)
        .bind::<Text, _>(role.as_str())
        .bind::<Integer, _>(i32::try_from(desired_replicas).unwrap_or(0))
        .bind::<Integer, _>(if effective == MachineState::Ready {
            i32::try_from(desired_replicas).unwrap_or(0)
        } else {
            0
        })
        .bind::<Text, _>(machine_state_text(effective))
        .bind::<BigInt, _>(i64::try_from(expected_generation.saturating_add(1)).unwrap_or(i64::MAX))
        .execute(&mut conn)
        .map_err(|error| format!("scale assignment update failed: {error}"))?;
        let updated = diesel::sql_query(
            "UPDATE scale_machines SET enrollment_generation = enrollment_generation + 1 \
             WHERE machine_id = $1 AND enrollment_generation = $2",
        )
        .bind::<Text, _>(machine_id)
        .bind::<BigInt, _>(i64::try_from(expected_generation).unwrap_or(0))
        .execute(&mut conn)
        .map_err(|error| format!("scale machine generation failed: {error}"))?;
        if updated != 1 {
            return Err("conflict: concurrent machine assignment update".to_string());
        }
        diesel::sql_query(
            "INSERT INTO scale_audit_log \
             (actor_id, tenant_id, action, machine_id, generation, at_ms, detail) \
             VALUES ($1, $2, 'assignment.update', $3, $4, $5, $6)",
        )
        .bind::<Text, _>(&actor.actor_id)
        .bind::<Text, _>(&actor.tenant_id)
        .bind::<Text, _>(machine_id)
        .bind::<BigInt, _>(i64::try_from(expected_generation.saturating_add(1)).unwrap_or(i64::MAX))
        .bind::<BigInt, _>(now_ms)
        .bind::<Text, _>(format!("{} => {} replicas", role.as_str(), desired_replicas))
        .execute(&mut conn)
        .map_err(|error| format!("scale audit insert failed: {error}"))?;
        let warning = if effective != MachineState::Ready {
            Some(format!("machine is {effective:?}; change pending"))
        } else {
            None
        };
        Ok(AssignmentChangePreview {
            machine_id: machine_id.to_string(),
            role,
            desired_replicas,
            affected_workloads: desired_replicas.saturating_mul(2),
            minimum_capacity_ok: desired_replicas == 0 || effective == MachineState::Ready,
            warning,
        })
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
        let machine = self
            .machine(machine_id)?
            .ok_or_else(|| "unknown machine".to_string())?;
        if !actor.can_view_machine(&machine.organization_id) {
            return Err("forbidden".to_string());
        }
        let mut conn = pool_get(&self.pool)?;
        diesel::sql_query(
            "UPDATE scale_machines SET drain = $2, \
               state = CASE WHEN $2 THEN 'draining' \
                            WHEN state = 'draining' THEN 'ready' ELSE state END \
             WHERE machine_id = $1",
        )
        .bind::<Text, _>(machine_id)
        .bind::<Bool, _>(drain)
        .execute(&mut conn)
        .map_err(|error| format!("scale machine drain failed: {error}"))?;
        diesel::sql_query(
            "INSERT INTO scale_audit_log \
             (actor_id, tenant_id, action, machine_id, generation, at_ms, detail) \
             VALUES ($1, $2, $3, $4, $5, $6, '')",
        )
        .bind::<Text, _>(&actor.actor_id)
        .bind::<Text, _>(&actor.tenant_id)
        .bind::<Text, _>(if drain { "machine.drain" } else { "machine.rejoin" })
        .bind::<Text, _>(machine_id)
        .bind::<BigInt, _>(i64::try_from(machine.enrollment_generation).unwrap_or(0))
        .bind::<BigInt, _>(now_ms)
        .execute(&mut conn)
        .map_err(|error| format!("scale drain audit failed: {error}"))?;
        Ok(())
    }

    pub fn summary_with_queue(&self, now_ms: i64) -> Result<ClusterSummary, String> {
        let mut conn = pool_get(&self.pool)?;
        let queue = diesel::sql_query(
            "SELECT \
               COUNT(*) FILTER (WHERE state IN ('queued', 'failed'))::bigint AS queued, \
               COALESCE(MAX(CASE WHEN state IN ('queued', 'failed') THEN \
                 GREATEST(0, $1 - GREATEST(next_attempt_at_ms, \
                   (EXTRACT(EPOCH FROM created_at) * 1000)::bigint)) \
                 ELSE 0 END), 0)::bigint AS oldest_age_ms \
             FROM scale_jobs",
        )
        .bind::<BigInt, _>(now_ms.max(0))
        .get_result::<QueueRow>(&mut conn)
        .map_err(|error| format!("scale queue summary failed: {error}"))?;
        drop(conn);
        self.summary(
            now_ms,
            u64::try_from(queue.queued).unwrap_or(0),
            u64::try_from(queue.oldest_age_ms).unwrap_or(0),
        )
    }

    pub fn summary(&self, now_ms: i64, queued_jobs: u64, oldest_wait_ms: u64) -> Result<ClusterSummary, String> {
        let machines = self.machines()?;
        Ok(summarize(
            &machines,
            &self.required_version,
            now_ms,
            self.heartbeat_ttl_ms,
            queued_jobs,
            oldest_wait_ms,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn machine_state_round_trips() {
        for state in [
            MachineState::Enrolling,
            MachineState::Ready,
            MachineState::Draining,
            MachineState::Maintenance,
            MachineState::Stale,
            MachineState::Revoked,
            MachineState::Unavailable,
        ] {
            assert_eq!(parse_machine_state(machine_state_text(state)), state);
        }
    }
}
