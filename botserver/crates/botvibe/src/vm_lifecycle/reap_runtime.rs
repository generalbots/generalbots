//! Runtime adapter wiring the Vibe lifecycle into the pure idle sweep (#4470).

use super::activity::{claim_idle_stop as claim_activity_stop, VmActivity};
use super::idle_sweep::{run_idle_sweep, ReapBackend, ReapReport, ReapRow};
use super::recovery::{vm_operation, ProviderState, VmOperationGuard};
use super::*;

impl ReapRow for VmInstance {
    type Project = Uuid;
    type Id = Uuid;
    type Version = DateTime<Utc>;

    fn id(&self) -> &Self::Id {
        &self.id
    }

    fn project(&self) -> &Self::Project {
        &self.project_id
    }

    fn container(&self) -> &str {
        &self.container_name
    }

    fn status(&self) -> &str {
        &self.status
    }

    fn env(&self) -> &str {
        &self.env
    }

    fn version(&self) -> Self::Version {
        self.updated_at
    }

    fn label(&self) -> String {
        self.id.to_string()
    }
}

struct LifecycleReapBackend<'a> {
    lifecycle: &'a VmLifecycle,
    _operation: Option<VmOperationGuard>,
    _idle_claim: Option<VmActivity>,
}

impl ReapBackend<VmInstance> for LifecycleReapBackend<'_> {
    fn begin_row(&mut self, row: &VmInstance) -> bool {
        match vm_operation(&self.lifecycle.pool, row.project_id, &row.env) {
            Ok(guard) => {
                self._operation = Some(guard);
                true
            }
            Err(_) => false,
        }
    }

    fn end_row(&mut self, _row: &VmInstance) {
        self._idle_claim = None;
        self._operation = None;
    }

    fn reload(&mut self, row: &VmInstance) -> Result<VmInstance, String> {
        self.lifecycle.lookup_by_id(&row.id)
    }

    fn claim_idle_stop(&mut self, row: &VmInstance, idle: std::time::Duration) -> bool {
        match claim_activity_stop(&row.container_name, idle) {
            Some(claim) => {
                self._idle_claim = Some(claim);
                true
            }
            None => false,
        }
    }

    fn release_idle_stop(&mut self, _row: &VmInstance) {
        self._idle_claim = None;
    }

    fn observe(&mut self, row: &VmInstance) -> Result<ProviderState, String> {
        self.lifecycle.provider_state(&row.container_name)
    }

    fn stop(&mut self, row: VmInstance) -> Result<(), String> {
        self.lifecycle.stop_observed(row).map(|_| ())
    }

    fn reconcile(
        &mut self,
        row: VmInstance,
        observed: Result<ProviderState, String>,
    ) -> Result<(), String> {
        self.lifecycle.reconcile_snapshot(row, observed).map(|_| ())
    }
}

pub(super) fn run_lifecycle_reap(
    lifecycle: &VmLifecycle,
    candidates: Vec<VmInstance>,
    idle: std::time::Duration,
) -> ReapReport {
    let mut backend = LifecycleReapBackend {
        lifecycle,
        _operation: None,
        _idle_claim: None,
    };
    run_idle_sweep(&mut backend, candidates, idle)
}
