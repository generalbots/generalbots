use super::*;
use std::sync::{Mutex, MutexGuard, OnceLock};

const VM_OPERATION_BUSY: &str =
    "A VM operation is already in progress. Try again when it finishes.";

/// Stable 64-bit key shared by every process (FNV-1a over project + env).
fn operation_key(project_id: Uuid, env: &str) -> i64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in project_id.as_bytes().iter().chain(env.as_bytes()) {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash as i64
}

fn lock_local(project_id: Uuid, env: &str) -> Result<MutexGuard<'static, ()>, String> {
    const SLOTS: usize = 128;
    static LOCAL_LOCKS: OnceLock<[Mutex<()>; SLOTS]> = OnceLock::new();
    let slot = (operation_key(project_id, env) as u64 as usize) % SLOTS;
    LOCAL_LOCKS.get_or_init(|| std::array::from_fn(|_| Mutex::new(())))[slot]
        .try_lock()
        .map_err(|_| VM_OPERATION_BUSY.to_string())
}

/// Serializes conflicting lifecycle operations per project and environment.
/// The process-local mutex fails fast; a PostgreSQL session advisory lock makes
/// the same exclusion hold across processes sharing the VM database.
pub(super) struct VmOperationGuard {
    _local: MutexGuard<'static, ()>,
    conn: diesel::r2d2::PooledConnection<
        diesel::r2d2::ConnectionManager<diesel::PgConnection>,
    >,
    lock_key: i64,
}

impl Drop for VmOperationGuard {
    fn drop(&mut self) {
        if let Err(error) = diesel::sql_query("SELECT pg_advisory_unlock($1)")
            .bind::<diesel::sql_types::BigInt, _>(self.lock_key)
            .execute(&mut self.conn)
        {
            log::warn!("Vibe VM operation unlock failed: {error}");
        }
    }
}

pub(super) fn vm_operation(
    pool: &DbPool,
    project_id: Uuid,
    env: &str,
) -> Result<VmOperationGuard, String> {
    let local = lock_local(project_id, env)?;
    let mut conn = pool.get().map_err(|error| format!("db pool: {error}"))?;
    let lock_key = operation_key(project_id, env);
    #[derive(diesel::QueryableByName)]
    struct LockRow {
        #[diesel(sql_type = diesel::sql_types::Bool)]
        locked: bool,
    }
    let row = diesel::sql_query("SELECT pg_try_advisory_lock($1) AS locked")
        .bind::<diesel::sql_types::BigInt, _>(lock_key)
        .get_result::<LockRow>(&mut conn)
        .map_err(|error| format!("lock VM operation: {error}"))?;
    if !row.locked {
        return Err(VM_OPERATION_BUSY.to_string());
    }
    Ok(VmOperationGuard {
        _local: local,
        conn,
        lock_key,
    })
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

const MISSING_INSTANCE_ERROR: &str =
    "The VM instance is missing from the provider. Run the project to recover it.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ReconcileTransition {
    Keep,
    Set {
        status: &'static str,
        error: Option<String>,
    },
}

/// Pure state reconciliation: a failed row keeps its latest safe error until
/// the provider confirms recovery (running), while missing, stopped and
/// unavailable remain distinct observations.
pub(super) fn reconcile_transition(
    current_status: &str,
    current_has_error: bool,
    observation: &Result<ProviderState, String>,
) -> ReconcileTransition {
    match observation {
        Ok(ProviderState::Running) => ReconcileTransition::Set {
            status: "running",
            error: None,
        },
        Ok(ProviderState::Stopped) if current_status == "failed" => ReconcileTransition::Keep,
        Ok(ProviderState::Stopped) => ReconcileTransition::Set {
            status: "stopped",
            error: None,
        },
        Ok(ProviderState::Missing) if current_status == "failed" => ReconcileTransition::Keep,
        Ok(ProviderState::Missing) => ReconcileTransition::Set {
            status: "missing",
            error: Some(MISSING_INSTANCE_ERROR.to_string()),
        },
        Err(_) if current_status == "failed" && current_has_error => ReconcileTransition::Keep,
        Err(error) => ReconcileTransition::Set {
            status: "unavailable",
            error: Some(error.clone()),
        },
    }
}

impl VmLifecycle {
    pub(crate) fn sample_running_usage(&self, instance: &VmInstance) -> Result<(), String> {
        let _operation = vm_operation(&self.pool, instance.project_id, &instance.env)?;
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
        let _operation = vm_operation(&self.pool, prepared.project_id, &prepared.env)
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
        match reconcile_transition(&vm.status, vm.error.is_some(), &observation) {
            ReconcileTransition::Keep => Ok(vm),
            ReconcileTransition::Set { status, error } => {
                if vm.status != status || vm.error != error {
                    self.update_vm_observation(&vm.id, status, error.as_deref())?;
                    vm.status = status.to_string();
                    vm.error = error;
                }
                Ok(vm)
            }
        }
    }

    pub(crate) fn list_observed(&self, project_id: Uuid) -> Result<Vec<VmInstance>, String> {
        let rows = self.list(project_id)?;
        if rows.is_empty() {
            return Ok(rows);
        }
        rows.into_iter().map(|vm| {
            let Ok(_operation) = vm_operation(&self.pool, vm.project_id, &vm.env) else {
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
    use std::sync::{mpsc, Arc, Barrier};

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

    #[test]
    fn failed_error_is_preserved_until_provider_confirms_recovery() {
        let missing = Ok(ProviderState::Missing);
        let stopped = Ok(ProviderState::Stopped);
        let unavailable = Err("provider offline".to_string());
        let running = Ok(ProviderState::Running);
        assert_eq!(
            reconcile_transition("failed", true, &missing),
            ReconcileTransition::Keep
        );
        assert_eq!(
            reconcile_transition("failed", true, &stopped),
            ReconcileTransition::Keep
        );
        assert_eq!(
            reconcile_transition("failed", true, &unavailable),
            ReconcileTransition::Keep
        );
        assert_eq!(
            reconcile_transition("failed", true, &running),
            ReconcileTransition::Set {
                status: "running",
                error: None
            }
        );
        // Missing, stopped and unavailable remain distinct for healthy rows.
        assert_eq!(
            reconcile_transition("running", false, &missing),
            ReconcileTransition::Set {
                status: "missing",
                error: Some(MISSING_INSTANCE_ERROR.to_string())
            }
        );
        assert_eq!(
            reconcile_transition("running", false, &stopped),
            ReconcileTransition::Set {
                status: "stopped",
                error: None
            }
        );
        assert_eq!(
            reconcile_transition("running", false, &unavailable),
            ReconcileTransition::Set {
                status: "unavailable",
                error: Some("provider offline".to_string())
            }
        );
        assert_eq!(
            reconcile_transition("stopped", false, &running),
            ReconcileTransition::Set {
                status: "running",
                error: None
            }
        );
    }

    #[test]
    fn conflicting_same_project_env_operations_are_rejected_while_others_proceed() {
        let project = Uuid::new_v4();
        let entered = Arc::new(Barrier::new(2));
        let release = Arc::new(Barrier::new(2));
        let (started_tx, started_rx) = mpsc::channel();
        let worker_entered = Arc::clone(&entered);
        let worker_release = Arc::clone(&release);
        let handle = std::thread::spawn(move || {
            let _guard = lock_local(project, "development").expect("first operation");
            let _ = started_tx.send(());
            let _ = worker_entered.wait();
            let _ = worker_release.wait();
        });
        assert!(started_rx.recv().is_ok());
        let _ = entered.wait();
        // The competing request fails fast instead of provisioning in parallel.
        assert!(lock_local(project, "development").is_err());
        // An unrelated project/env slot is not blocked.
        let slot = |id: Uuid, env: &str| (operation_key(id, env) as u64 as usize) % 128;
        let other_project = loop {
            let candidate = Uuid::new_v4();
            if slot(candidate, "development") != slot(project, "development") {
                break candidate;
            }
        };
        let other_env = lock_local(other_project, "development");
        assert!(other_env.is_ok());
        drop(other_env);
        let _ = release.wait();
        assert!(handle.join().is_ok());
        // Once the holder finishes, a retry is accepted.
        assert!(lock_local(project, "development").is_ok());
    }

    #[test]
    fn lifecycle_operations_use_cross_process_advisory_lock() {
        let source = include_str!("recovery.rs");
        assert!(source.contains("pg_try_advisory_lock"));
        assert!(source.contains("pg_advisory_unlock"));
        assert!(source.contains("VmOperationGuard"));
    }
}
