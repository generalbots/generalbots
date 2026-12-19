//! Recording provisioner and fixture helpers for issue #4472 botcheck tests.

use super::workspace_run_tier_plan::{
    check_vm_reuse_fields, prepare_run_vm, DevVmProvisioner, RunVmFailure, RunVmSpec,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RecordedRow {
    pub(crate) id: String,
    pub(crate) project_id: String,
    pub(crate) branch_id: String,
    pub(crate) project_name: String,
    pub(crate) env: String,
    pub(crate) tier: String,
    pub(crate) status: String,
    pub(crate) runner_enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CapturedCall {
    pub(crate) project_name: String,
    pub(crate) env: String,
    pub(crate) tier: String,
    pub(crate) runner_enabled: bool,
}

pub(crate) struct RecordingProvisioner {
    pub(crate) project_id: String,
    pub(crate) branch_id: String,
    pub(crate) rows: Vec<RecordedRow>,
    pub(crate) provisions: Vec<CapturedCall>,
    pub(crate) reuses: Vec<CapturedCall>,
}

impl RecordingProvisioner {
    pub(crate) fn new(project_id: &str, branch_id: &str) -> Self {
        Self {
            project_id: project_id.to_string(),
            branch_id: branch_id.to_string(),
            rows: Vec::new(),
            provisions: Vec::new(),
            reuses: Vec::new(),
        }
    }

    pub(crate) fn provider_calls(&self) -> usize {
        self.provisions.len() + self.reuses.len()
    }
}

impl DevVmProvisioner for RecordingProvisioner {
    type Vm = RecordedRow;

    fn ensure_dev_vm(
        &mut self,
        project_name: &str,
        request: &RunVmSpec,
    ) -> Result<RecordedRow, String> {
        let existing = self
            .rows
            .iter()
            .find(|row| row.env == request.env)
            .cloned();
        if let Some(row) = existing {
            check_vm_reuse_fields(
                &row.branch_id,
                &row.tier,
                &self.branch_id,
                Some(&request.tier),
            )?;
            self.reuses.push(CapturedCall {
                project_name: project_name.to_string(),
                env: request.env.clone(),
                tier: request.tier.clone(),
                runner_enabled: request.runner_enabled,
            });
            return Ok(row);
        }
        let id = format!("vm-{}", self.rows.len() + 1);
        let row = RecordedRow {
            id,
            project_id: self.project_id.clone(),
            branch_id: self.branch_id.clone(),
            project_name: project_name.to_string(),
            env: request.env.clone(),
            tier: request.tier.clone(),
            status: "running".to_string(),
            runner_enabled: request.runner_enabled,
        };
        self.provisions.push(CapturedCall {
            project_name: project_name.to_string(),
            env: request.env.clone(),
            tier: request.tier.clone(),
            runner_enabled: request.runner_enabled,
        });
        self.rows.push(row.clone());
        Ok(row)
    }
}

pub(crate) fn run_with_flags(
    provider: &mut RecordingProvisioner,
    project_type: &str,
    payload: &serde_json::Value,
    project_name: &str,
    admin: bool,
) -> Result<RecordedRow, RunVmFailure> {
    prepare_run_vm(
        provider,
        project_type,
        payload,
        project_name,
        || {
            if admin {
                Ok(())
            } else {
                Err("forbidden: role 'viewer' requires 'admin'".to_string())
            }
        },
        || Ok(()),
    )
}
