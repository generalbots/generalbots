use super::*;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Mutex, MutexGuard, OnceLock};

/// The lifecycle driver operates on the local provider. Keep competing
/// requests in this process from making conflicting changes to one VM.
pub(super) fn vm_operation(project_id: Uuid, env: &str) -> Result<MutexGuard<'static, ()>, String> {
    const SLOTS: usize = 128;
    static LOCKS: OnceLock<[Mutex<()>; SLOTS]> = OnceLock::new();
    let mut key = DefaultHasher::new();
    (project_id, env).hash(&mut key);
    LOCKS.get_or_init(|| std::array::from_fn(|_| Mutex::new(())))[key.finish() as usize % SLOTS]
        .try_lock()
        .map_err(|_| "A VM operation is already in progress. Try again when it finishes.".to_string())
}

#[derive(Debug, Clone)]
pub(crate) struct RunFailure {
    pub(crate) phase: &'static str,
    pub(crate) reason: String,
    pub(crate) serving_revision: Option<String>,
    pub(crate) attempted_revision: Option<String>,
}

impl RunFailure {
    pub(crate) fn new(phase: &'static str, reason: impl Into<String>) -> Self {
        Self {
            phase,
            reason: reason.into(),
            serving_revision: None,
            attempted_revision: None,
        }
    }

    pub(crate) fn with_revisions(
        mut self,
        serving_revision: Option<String>,
        attempted_revision: Option<String>,
    ) -> Self {
        self.serving_revision = serving_revision;
        self.attempted_revision = attempted_revision;
        self
    }
}

/// Successful development Run result: URL plus the revision actually serving.
#[derive(Debug, Clone)]
pub(crate) struct DevRunSuccess {
    pub(crate) url: String,
    pub(crate) revision: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ProviderState {
    Running,
    Stopped,
    Missing,
}

pub(super) fn instance_state(snapshot: &serde_json::Value, name: &str) -> Result<ProviderState, String> {
    let rows = snapshot.as_array().ok_or_else(|| "Invalid VM inventory".to_string())?;
    let Some(instance) = rows.iter().find(|row| row["name"].as_str() == Some(name)) else {
        return Ok(ProviderState::Missing);
    };
    match instance["status"].as_str() {
        Some(status) if status.eq_ignore_ascii_case("running") => Ok(ProviderState::Running),
        Some(status) if status.eq_ignore_ascii_case("stopped") => Ok(ProviderState::Stopped),
        _ => Err("The VM provider did not confirm a running or stopped state".to_string()),
    }
}

impl VmLifecycle {
    pub(crate) fn sample_running_usage(&self, instance: &VmInstance) -> Result<(), String> {
        let _operation = vm_operation(instance.project_id, &instance.env)?;
        let vm = self.lookup_by_id(&instance.id)?;
        if vm.status != "running" {
            return Ok(());
        }
        match self.provider_state(&vm.container_name) {
            Ok(ProviderState::Running) => self.update_vm_observation(&vm.id, "running", None),
            observed => self.reconcile_snapshot(vm, observed).map(|_| ()),
        }
    }

    pub(super) fn provider_state(&self, name: &str) -> Result<ProviderState, String> {
        self.skip_if_unavailable()?;
        instance_state(&self.linux_list()?, name)
    }

    pub(crate) fn run_prepared_dev_app_phased(
        &self,
        prepared: &VmInstance,
        files: &[serde_json::Value],
        port: u16,
        database_url: Option<&str>,
        config: &crate::vm_incus::RunConfig,
    ) -> Result<DevRunSuccess, RunFailure> {
        let _operation = vm_operation(prepared.project_id, &prepared.env)
            .map_err(|error| RunFailure::new("provision", error))?;
        let vm = self
            .lookup_by_id(&prepared.id)
            .map_err(|error| RunFailure::new("provision", error))?;
        let _activity = super::hold_vm_activity(&vm.container_name)
            .map_err(|error| RunFailure::new("provision", error))?;
        if vm.updated_at != prepared.updated_at || vm.status != "running" {
            return Err(RunFailure::new(
                "provision",
                "The VM changed during startup. Run the project again.",
            ));
        }
        let observed = self.provider_state(&vm.container_name);
        let vm = self
            .reconcile_snapshot(vm, observed)
            .map_err(|error| RunFailure::new("provision", error))?;
        if vm.status != "running" {
            return Err(RunFailure::new(
                "provision",
                vm.error
                    .unwrap_or_else(|| "The VM stopped during startup".to_string()),
            ));
        }
        let result = self.run_dev_app_phased(&vm.container_name, files, port, database_url, config);
        if result.is_err() {
            let observation = self.provider_state(&vm.container_name);
            if let Err(error) = self.reconcile_snapshot(vm.clone(), observation) {
                log::warn!(
                    "Vibe run: reconcile VM {} after failure: {error}",
                    vm.container_name
                );
            }
        }
        result
    }

    pub(super) fn mark_unavailable(&self, inst: &VmInstance, error: &str) -> Result<(), String> {
        // Preserve the last provisioning failure when we cannot inspect the
        // provider. Once recovery succeeds, a confirmed status clears it.
        if inst.status == "failed" && inst.error.is_some() {
            return Ok(());
        }
        self.update_vm_observation(&inst.id, "unavailable", Some(error))
    }

    pub(super) fn reconcile_snapshot(
        &self,
        mut vm: VmInstance,
        observation: Result<ProviderState, String>,
    ) -> Result<VmInstance, String> {
        let (status, error) = match observation {
            Ok(ProviderState::Running) => ("running", None),
            Ok(ProviderState::Stopped) if vm.status == "failed" => return Ok(vm),
            Ok(ProviderState::Stopped) => ("stopped", None),
            Ok(ProviderState::Missing) if vm.status == "failed" => return Ok(vm),
            Ok(ProviderState::Missing) => (
                "missing",
                Some("The VM instance is missing from the provider. Run the project to recover it.".to_string()),
            ),
            Err(_) if vm.status == "failed" && vm.error.is_some() => return Ok(vm),
            Err(error) => ("unavailable", Some(error)),
        };
        if vm.status != status || vm.error != error {
            self.update_vm_observation(&vm.id, status, error.as_deref())?;
            vm.status = status.to_string();
            vm.error = error;
        }
        Ok(vm)
    }

    pub(crate) fn list_observed(&self, project_id: Uuid) -> Result<Vec<VmInstance>, String> {
        let rows = self.list(project_id)?;
        if rows.is_empty() {
            return Ok(rows);
        }
        rows.into_iter().map(|vm| {
            let Ok(_operation) = vm_operation(vm.project_id, &vm.env) else {
                return Ok(VmInstance { status: "busy".to_string(), ..vm });
            };
            let current = self.lookup_by_id(&vm.id)?;
            let observed = self.provider_state(&current.container_name);
            self.reconcile_snapshot(current, observed)
        }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_stopped_and_unavailable_are_different_observations() {
        let snapshot = serde_json::json!([
            {"name": "online", "status": "Running"},
            {"name": "offline", "status": "Stopped"},
            {"name": "frozen", "status": "Frozen"}
        ]);
        assert_eq!(instance_state(&snapshot, "online"), Ok(ProviderState::Running));
        assert_eq!(instance_state(&snapshot, "offline"), Ok(ProviderState::Stopped));
        assert_eq!(instance_state(&snapshot, "absent"), Ok(ProviderState::Missing));
        assert!(instance_state(&snapshot, "frozen").is_err());
        assert!(instance_state(&serde_json::Value::Null, "absent").is_err());
    }
}
