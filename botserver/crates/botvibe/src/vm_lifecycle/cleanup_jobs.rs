//! #4512 — durable persistence for VM deletion ownership and cleanup jobs.

use diesel::connection::Connection;
use diesel::OptionalExtension;

use super::recovery::ProviderState;
use super::*;

pub const VM_CLEANUP_SCHEMA: &str = r"
CREATE TABLE IF NOT EXISTS vm_cleanup_jobs (
    vm_id UUID PRIMARY KEY,
    project_id UUID NOT NULL,
    org_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
    branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
    project_name VARCHAR(255) NOT NULL DEFAULT '',
    env VARCHAR(16) NOT NULL DEFAULT 'development',
    container_name VARCHAR(255) NOT NULL,
    phase VARCHAR(32) NOT NULL DEFAULT 'check',
    attempts INTEGER NOT NULL DEFAULT 0,
    last_error TEXT,
    requested_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_vm_cleanup_jobs_project ON vm_cleanup_jobs(project_id);
";

#[derive(Debug, Clone)]
pub(super) struct CleanupTarget {
    pub(super) vm_id: Uuid,
    pub(super) project_id: Uuid,
    pub(super) org_id: Uuid,
    pub(super) branch_id: Uuid,
    pub(super) project_name: String,
    pub(super) env: String,
    pub(super) container_name: String,
}

impl CleanupTarget {
    pub(super) fn from_instance(vm: &VmInstance) -> Self {
        Self {
            vm_id: vm.id,
            project_id: vm.project_id,
            org_id: vm.org_id,
            branch_id: vm.branch_id,
            project_name: vm.project_name.clone(),
            env: vm.env.clone(),
            container_name: vm.container_name.clone(),
        }
    }

    pub(super) fn from_job(job: &CleanupJob) -> Self {
        Self {
            vm_id: job.vm_id,
            project_id: job.project_id,
            org_id: job.org_id,
            branch_id: job.branch_id,
            project_name: job.project_name.clone(),
            env: job.env.clone(),
            container_name: job.container_name.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub(super) struct CleanupJob {
    pub(super) vm_id: Uuid,
    pub(super) project_id: Uuid,
    pub(super) org_id: Uuid,
    pub(super) branch_id: Uuid,
    pub(super) project_name: String,
    pub(super) env: String,
    pub(super) container_name: String,
    pub(super) phase: String,
}

#[derive(diesel::QueryableByName)]
struct CleanupJobRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    vm_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    project_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    org_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    branch_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    project_name: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    env: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    container_name: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    phase: String,
}

impl CleanupJobRow {
    fn into_job(self) -> CleanupJob {
        CleanupJob {
            vm_id: self.vm_id,
            project_id: self.project_id,
            org_id: self.org_id,
            branch_id: self.branch_id,
            project_name: self.project_name,
            env: self.env,
            container_name: self.container_name,
            phase: self.phase,
        }
    }
}

#[derive(diesel::QueryableByName)]
struct ProvisionedCell {
    #[diesel(sql_type = diesel::sql_types::Bool)]
    provision_attempted: bool,
}

impl VmLifecycle {
    /// Durable marker written before any provider provisioning call. Rows with
    /// `provision_attempted = FALSE` are known never to have been provisioned.
    pub(crate) fn mark_provision_attempted(&self, vm_id: Uuid) -> Result<(), String> {
        let mut conn = self.conn()?;
        diesel::sql_query(
            "UPDATE vm_instances SET provision_attempted = TRUE, updated_at = NOW() WHERE id = $1",
        )
        .bind::<diesel::sql_types::Uuid, _>(vm_id)
        .execute(&mut conn)
        .map_err(|e| format!("mark vm provisioning attempt: {e}"))?;
        Ok(())
    }

    pub(super) fn vm_provision_attempted(&self, vm_id: Uuid) -> Result<bool, String> {
        let mut conn = self.conn()?;
        let row = diesel::sql_query("SELECT provision_attempted FROM vm_instances WHERE id = $1")
            .bind::<diesel::sql_types::Uuid, _>(vm_id)
            .get_result::<ProvisionedCell>(&mut conn)
            .map_err(|e| format!("lookup vm provisioning state: {e}"))?;
        Ok(row.provision_attempted)
    }

    pub(super) fn find_vm(&self, id: Uuid) -> Result<Option<VmInstance>, String> {
        let mut conn = self.conn()?;
        let row = diesel::sql_query(
            "SELECT id, project_id, org_id, branch_id, project_name, env, tier, status, \
             container_name, runner_enabled, error, created_at, updated_at \
             FROM vm_instances WHERE id = $1",
        )
        .bind::<diesel::sql_types::Uuid, _>(id)
        .get_result::<VmRow>(&mut conn)
        .optional()
        .map_err(|e| format!("vm lookup: {e}"))?;
        Ok(row.map(VmRow::into_vm))
    }

    pub(super) fn lookup_cleanup_job(&self, vm_id: Uuid) -> Result<Option<CleanupJob>, String> {
        let mut conn = self.conn()?;
        let row = diesel::sql_query(
            "SELECT vm_id, project_id, org_id, branch_id, project_name, env, container_name, phase \
             FROM vm_cleanup_jobs WHERE vm_id = $1",
        )
        .bind::<diesel::sql_types::Uuid, _>(vm_id)
        .get_result::<CleanupJobRow>(&mut conn)
        .optional()
        .map_err(|e| format!("lookup vm cleanup job: {e}"))?;
        Ok(row.map(CleanupJobRow::into_job))
    }

    pub(super) fn query_cleanup_jobs(
        &self,
        project_id: Option<Uuid>,
    ) -> Result<Vec<CleanupJob>, String> {
        let mut conn = self.conn()?;
        let rows = match project_id {
            Some(project_id) => diesel::sql_query(
                "SELECT vm_id, project_id, org_id, branch_id, project_name, env, container_name, phase \
                 FROM vm_cleanup_jobs WHERE project_id = $1 ORDER BY requested_at, vm_id",
            )
            .bind::<diesel::sql_types::Uuid, _>(project_id)
            .load::<CleanupJobRow>(&mut conn),
            None => diesel::sql_query(
                "SELECT vm_id, project_id, org_id, branch_id, project_name, env, container_name, phase \
                 FROM vm_cleanup_jobs ORDER BY requested_at, vm_id",
            )
            .load::<CleanupJobRow>(&mut conn),
        }
        .map_err(|e| format!("list vm cleanup jobs: {e}"))?;
        Ok(rows.into_iter().map(CleanupJobRow::into_job).collect())
    }

    pub(super) fn ensure_cleanup_job(&self, target: &CleanupTarget) -> Result<(), String> {
        let mut conn = self.conn()?;
        diesel::sql_query(
            "INSERT INTO vm_cleanup_jobs \
             (vm_id, project_id, org_id, branch_id, project_name, env, container_name, phase, requested_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, NOW(), NOW()) \
             ON CONFLICT (vm_id) DO UPDATE SET \
               project_id = EXCLUDED.project_id, \
               org_id = EXCLUDED.org_id, \
               branch_id = EXCLUDED.branch_id, \
               project_name = EXCLUDED.project_name, \
               env = EXCLUDED.env, \
               container_name = EXCLUDED.container_name, \
               updated_at = NOW()",
        )
        .bind::<diesel::sql_types::Uuid, _>(target.vm_id)
        .bind::<diesel::sql_types::Uuid, _>(target.project_id)
        .bind::<diesel::sql_types::Uuid, _>(target.org_id)
        .bind::<diesel::sql_types::Uuid, _>(target.branch_id)
        .bind::<diesel::sql_types::Text, _>(&target.project_name)
        .bind::<diesel::sql_types::Text, _>(&target.env)
        .bind::<diesel::sql_types::Text, _>(&target.container_name)
        .bind::<diesel::sql_types::Text, _>("check")
        .execute(&mut conn)
        .map_err(|e| format!("record vm cleanup intent: {e}"))?;
        Ok(())
    }

    pub(super) fn set_cleanup_phase(&self, vm_id: Uuid, phase: &str) -> Result<(), String> {
        let mut conn = self.conn()?;
        let affected = diesel::sql_query(
            "UPDATE vm_cleanup_jobs SET phase = $2, last_error = NULL, updated_at = NOW() WHERE vm_id = $1",
        )
        .bind::<diesel::sql_types::Uuid, _>(vm_id)
        .bind::<diesel::sql_types::Text, _>(phase)
        .execute(&mut conn)
        .map_err(|e| format!("record vm cleanup phase: {e}"))?;
        if affected == 0 {
            return Err("VM cleanup job is missing".to_string());
        }
        Ok(())
    }

    pub(super) fn mark_cleanup_failure(
        &self,
        vm_id: Uuid,
        phase: &str,
        error: &str,
    ) -> Result<(), String> {
        let mut conn = self.conn()?;
        diesel::sql_query(
            "UPDATE vm_cleanup_jobs \
             SET phase = $2, last_error = $3, attempts = attempts + 1, updated_at = NOW() \
             WHERE vm_id = $1",
        )
        .bind::<diesel::sql_types::Uuid, _>(vm_id)
        .bind::<diesel::sql_types::Text, _>(phase)
        .bind::<diesel::sql_types::Text, _>(error)
        .execute(&mut conn)
        .map_err(|e| format!("record vm cleanup failure: {e}"))?;
        Ok(())
    }

    pub(super) fn finish_cleanup(&self, vm_id: Uuid) -> Result<(), String> {
        // Capture the identity before the row retires so every confirmed
        // cleanup path (single VM, project/bulk delete, boot/periodic retry)
        // projects `deleted` to the placement store, not just the single-VM
        // wrapper.
        let deleted = self.find_vm(vm_id)?;
        let mut conn = self.conn()?;
        let result: Result<(), diesel::result::Error> = conn.transaction(|conn| {
            diesel::sql_query("DELETE FROM vm_instances WHERE id = $1")
                .bind::<diesel::sql_types::Uuid, _>(vm_id)
                .execute(conn)?;
            diesel::sql_query("DELETE FROM vm_cleanup_jobs WHERE vm_id = $1")
                .bind::<diesel::sql_types::Uuid, _>(vm_id)
                .execute(conn)?;
            Ok(())
        });
        result.map_err(|e| format!("finish vm cleanup: {e}"))?;
        drop(conn);
        if let Some(inst) = deleted {
            crate::placement_sync::sync_vm_placement(&self.pool, &inst, "deleted");
        }
        Ok(())
    }

    pub(super) fn target_observation(
        &self,
        name: &str,
    ) -> Result<(ProviderState, Option<String>), String> {
        self.skip_if_unavailable()?;
        let list = self.linux_list()?;
        let state = super::recovery::instance_state(&list, name)?;
        let marker = list
            .as_array()
            .and_then(|rows| rows.iter().find(|row| row["name"].as_str() == Some(name)))
            .and_then(|row| row["config"]["user.vibe.vm_id"].as_str())
            .map(|value| value.to_string());
        Ok((state, marker))
    }
}
