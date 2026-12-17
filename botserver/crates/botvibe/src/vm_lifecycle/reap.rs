//! `vm_lifecycle::reap` — split per #1443 (AGENTS.md 450-line rule).

use super::*;
use super::recovery::{vm_operation, ProviderState};

pub(crate) fn check_vm_reuse(vm: &VmInstance, branch_id: Uuid, requested_tier: Option<&str>) -> Result<(), String> {
    if vm.branch_id != branch_id {
        return Err("The existing VM does not belong to this project branch".to_string());
    }
    if let Some(tier) = requested_tier {
        if vm.tier != tier {
            return Err(format!(
                "This environment already has a {} VM. The project requests {tier}. Update the project size to {} or ask an administrator to replace the VM.",
                vm.tier, vm.tier
            ));
        }
    }
    Ok(())
}

/// Surfaces an unresolved first-provision cleanup so a failed Run never looks
/// like a clean, retryable provisioning failure while an owned VM still exists.
pub(super) fn partial_cleanup_failure(original: &str, cleanup: &str) -> String {
    format!(
        "{original} The partial VM cleanup is unresolved: {cleanup}"
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum IdleReapAction {
    Skip,
    Reconcile,
    Stop,
}

/// Automatic idle stops apply only to confirmed running, eligible
/// nonproduction rows. Non-running/missing observations reconcile instead of
/// stopping, and the failure reason stays intact.
pub(super) fn idle_reap_action(
    status: &str,
    env: &str,
    idle_eligible: bool,
    observed: &Result<ProviderState, String>,
) -> IdleReapAction {
    if status != "running" || env == "production" || !idle_eligible {
        return IdleReapAction::Skip;
    }
    match observed {
        Ok(ProviderState::Running) => IdleReapAction::Stop,
        _ => IdleReapAction::Reconcile,
    }
}

/// Containers already reported missing by the prod-VM guard. The guard runs on
/// a timer, so without this it repeats the same warning for the same rows on
/// every cycle; the warning is emitted once per missing container instead.
pub(crate) fn missing_container_reports(
) -> &'static std::sync::Mutex<std::collections::HashSet<String>> {
    static REPORTS: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> =
        std::sync::OnceLock::new();
    REPORTS.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
}

impl VmResult {
    pub fn ok(vm: VmInstance) -> Self {
        Self {
            success: true,
            vm: Some(vm),
            vms: None,
            error: None,
        }
    }
    pub fn ok_list(vms: Vec<VmInstance>) -> Self {
        Self {
            success: true,
            vm: None,
            vms: Some(vms),
            error: None,
        }
    }
    pub fn err(msg: String) -> Self {
        Self {
            success: false,
            vm: None,
            vms: None,
            error: Some(msg),
        }
    }
    pub fn deleted() -> Self {
        Self {
            success: true,
            vm: None,
            vms: None,
            error: None,
        }
    }
}

impl VmLifecycle {
    /// Expose the DB pool so asset cleanup (domain unbind etc.) can share
    /// the same connection pool instead of opening its own.
    pub fn pool(&self) -> &DbPool {
        &self.pool
    }

    /// Look up a project VM by its container name so terminal reconnect can
    /// reconcile the persisted lifecycle state with the provider.
    pub fn find_by_container(&self, container_name: &str) -> Result<Option<VmInstance>, String> {
        self.lookup_by_container_name(container_name)
    }

    pub(crate) fn conn(
        &self,
    ) -> Result<
        diesel::r2d2::PooledConnection<diesel::r2d2::ConnectionManager<diesel::PgConnection>>,
        String,
    > {
        self.pool.get().map_err(|e| format!("db pool: {e}"))
    }

    /// Ensure the project has a VM for `env`; if missing, insert the row,
    /// create (or start) the Incus container, and mark it running.
    ///
    /// #924 — a lookup error must not be mistaken for "not found" (which would
    /// attempt a duplicate insert), the insert is idempotent against the
    /// unique `(project_id, env)` index, and a provisioning failure marks the
    /// row `failed` with the underlying error instead of leaving it `created`.
    pub fn create_project_vm(
        &self,
        project_id: Uuid,
        branch_id: Uuid,
        project_name: &str,
        req: &CreateVmRequest,
    ) -> Result<VmInstance, String> {
        self.ensure_project_vm(project_id, branch_id, project_name, req, false)
    }

    pub(crate) fn create_project_vm_at_tier(
        &self,
        project_id: Uuid,
        branch_id: Uuid,
        project_name: &str,
        req: &CreateVmRequest,
    ) -> Result<VmInstance, String> {
        self.ensure_project_vm(project_id, branch_id, project_name, req, true)
    }

    fn ensure_project_vm(
        &self,
        project_id: Uuid,
        branch_id: Uuid,
        project_name: &str,
        req: &CreateVmRequest,
        require_requested_tier: bool,
    ) -> Result<VmInstance, String> {
        let (env, tier) = Self::validate(req)?;
        let _operation = vm_operation(&self.pool, project_id, &env)?;
        // #2648 — the container name embeds the tenant tag, so two branches
        // with an identically named project provision distinct instances.
        let container = Self::container_name(project_name, &env, req.runner_enabled, branch_id);
        if Self::is_protected_container_name(project_name) {
            return Err(format!(
                "project name '{}' resolves to a protected platform container name; choose another name",
                project_name
            ));
        }

        // #2648 — defense in depth: even though the name is now tenant-scoped,
        // prove that the row owning this name belongs to the requesting
        // project AND branch before touching an existing Incus instance.
        if let Some(owner) = self.lookup_by_container_name(&container)? {
            if owner.project_id != project_id || owner.branch_id != branch_id {
                return Err(format!(
                    "container '{container}' is owned by another project/branch; refusing cross-tenant adoption"
                ));
            }
        }

        // Idempotent upsert against the unique `(project_id, env)` index so
        // concurrent create requests converge on one row instead of racing a
        // check-then-act insert.
        let mut conn = self.conn()?;
        diesel::sql_query(
            "INSERT INTO vm_instances (project_id, branch_id, project_name, env, tier, status, container_name, runner_enabled, provision_attempted, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, 'created', $6, $7, FALSE, NOW(), NOW())
             ON CONFLICT (project_id, env) DO NOTHING",
        )
        .bind::<diesel::sql_types::Uuid, _>(project_id)
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .bind::<diesel::sql_types::Text, _>(project_name)
        .bind::<diesel::sql_types::Text, _>(&env)
        .bind::<diesel::sql_types::Text, _>(&tier)
        .bind::<diesel::sql_types::Text, _>(&container)
        .bind::<diesel::sql_types::Bool, _>(req.runner_enabled)
        .execute(&mut conn)
        .map_err(|e| format!("insert vm: {e}"))?;
        drop(conn);

        let inst = self.lookup(&project_id, &env)?;
        check_vm_reuse(&inst, branch_id, require_requested_tier.then_some(tier.as_str()))?;

        if let Err(error) = self.skip_if_unavailable() {
            self.mark_unavailable(&inst, &error)?;
            return Err(error);
        }
        let _activity = super::hold_vm_activity(&inst.container_name)?;
        // #4462 — remember whether the container already existed so a failed
        // first provision can release the partial instance it just created
        // without touching a reused project VM. When the probe fails, assume
        // it existed and let the next retry reconcile it.
        let existed_before = match self.linux_exists(&inst.container_name) {
            Ok(value) => value,
            Err(error) => {
                log::warn!(
                    "Vibe provision: could not inspect {} before provisioning: {error}",
                    inst.container_name
                );
                true
            }
        };

        // A concurrent request may have inserted the winning row. Provision
        // the persisted identity and tier, so every request converges on it.
        let result = (|| {
            // A running row whose container disappeared cannot bill through
            // the interruption and into the newly provisioned instance.
            if inst.status == "running" {
                let observed = self.provider_state(&inst.container_name)?;
                if observed != super::recovery::ProviderState::Running {
                    self.reconcile_snapshot(inst.clone(), Ok(observed))?;
                }
            }
            self.mark_provision_attempted(inst.id)?;
            self.provision_container(&inst.container_name, &inst.tier, inst.id)?;
            match self.provider_state(&inst.container_name)? {
                super::recovery::ProviderState::Running => Ok(()),
                _ => Err("The VM provider did not confirm startup".to_string()),
            }
        })();
        if let Err(e) = result {
            let mut failure = e;
            if !existed_before {
                let cleanup = match self.linux_exists(&inst.container_name) {
                    Ok(true) => self.linux_delete(&inst.container_name),
                    Ok(false) => Ok(()),
                    Err(cleanup) => Err(cleanup),
                };
                if let Err(cleanup) = cleanup {
                    failure = partial_cleanup_failure(&failure, &cleanup);
                    log::error!(
                        "Vibe provision: unresolved cleanup for {}: {cleanup}",
                        inst.container_name
                    );
                }
            }
            self.set_failed(&inst.id, &failure)?;
            return Err(failure);
        }
        self.set_status(&inst.id, "running")?;
        self.lookup(&project_id, &env)
    }

    /// Prod-VM guard (#1271): production VMs stay running forever once
    /// deployed. Starts every `production` VM whose container exists but is
    /// not running (host reboot, manual stop, crash) and syncs the row back
    /// to `running`. Missing containers are reported so the operator can
    /// redeploy. Returns the container names that were (re)started.
    pub fn ensure_prod_running(&self) -> Result<Vec<String>, String> {
        let vms = self.list_all()?;
        if vms.is_empty() || !self.linux_available() {
            return Ok(Vec::new());
        }
        let mut started: Vec<String> = Vec::new();
        for vm in vms {
            if vm.env != "production" {
                continue;
            }
            let Ok(_operation) = vm_operation(&self.pool, vm.project_id, &vm.env) else {
                continue;
            };
            let vm = match self.lookup_by_id(&vm.id) {
                Ok(current) => current,
                Err(error) => {
                    log::warn!("Vibe prod-VM guard: could not reload VM {}: {error}", vm.id);
                    continue;
                }
            };
            match self.linux_exists(&vm.container_name) {
                Ok(false) => {
                    // #1444 M3 — a pruned prod container must fail honestly:
                    // the row used to stay `running` forever (the reaper
                    // skips production), so the published URL 502'd until a
                    // manual redeploy. The row is marked `failed` once with
                    // the reason; the UI/proxy stop showing running and the
                    // operator redeploys (which recreates + resyncs).
                    if vm.status != "failed" {
                        let already_reported = missing_container_reports()
                            .lock()
                            .map(|mut reported| !reported.insert(vm.container_name.clone()))
                            .unwrap_or(false);
                        if !already_reported {
                            log::warn!(
                                "Vibe prod-VM guard: {} row exists but container is missing — marking failed (redeploy to recreate)",
                                vm.container_name
                            );
                        }
                        if let Err(e) = self.set_failed(
                            &vm.id,
                            "production container is missing (pruned?) — redeploy to recreate",
                        ) {
                            log::error!(
                                "Vibe prod-VM guard: mark {} failed: {e}",
                                vm.container_name
                            );
                        }
                    }
                }
                Ok(true) => {
                    // The container is back: allow a future disappearance to
                    // warn again instead of staying suppressed.
                    if let Ok(mut reported) = missing_container_reports().lock() {
                        reported.remove(&vm.container_name);
                    }
                    match self.linux_running(&vm.container_name) {
                        Ok(true) => {
                            // #1444 M3 — heal a row a previous guard marked
                            // failed once the container is genuinely back.
                            if vm.status == "failed" {
                                if let Err(e) = self.set_status(&vm.id, "running") {
                                    log::error!(
                                        "Vibe prod-VM guard: heal status for {} failed: {e}",
                                        vm.container_name
                                    );
                                }
                            }
                        }
                        Ok(false) => match self.update_vm_observation(&vm.id, "stopped", None)
                            .and_then(|()| self.linux_start(&vm.container_name))
                            .and_then(|()| match self.provider_state(&vm.container_name)? {
                                super::recovery::ProviderState::Running => Ok(()),
                                _ => Err("The provider did not confirm starting the VM".to_string()),
                            }) {
                            Ok(()) => {
                                if let Err(e) = self.set_status(&vm.id, "running") {
                                    log::error!(
                                        "Vibe prod-VM guard: sync status for {} failed: {e}",
                                        vm.container_name
                                    );
                                }
                                started.push(vm.container_name.clone());
                            }
                            Err(e) => log::error!(
                                "Vibe prod-VM guard: start {} failed: {e}",
                                vm.container_name
                            ),
                        },
                        Err(e) => log::error!(
                            "Vibe prod-VM guard: check {} failed: {e}",
                            vm.container_name
                        ),
                    }
                }
                Err(e) => log::error!(
                    "Vibe prod-VM guard: probe {} failed: {e}",
                    vm.container_name
                ),
            }
        }
        Ok(started)
    }

    /// Lists every VM across all projects (reaper / admin sweep).
    pub fn list_all(&self) -> Result<Vec<VmInstance>, String> {
        let mut conn = self.conn()?;
        let rows = diesel::sql_query(
            "SELECT id, project_id, org_id, branch_id, project_name, env, tier, status, \
             container_name, runner_enabled, error, created_at, updated_at \
             FROM vm_instances ORDER BY created_at",
        )
        .load::<VmRow>(&mut conn)
        .map_err(|e| format!("list all vms: {e}"))?;
        Ok(rows.into_iter().map(|row| row.into_vm()).collect())
    }

    /// Stops only running dev VMs without recent or in-flight activity.
    ///
    /// #2570 — a project is never destroyed by the clock. The previous sweep
    /// deleted every non-production VM older than seven days, so a user who
    /// came back to a project found their work gone with no warning and no way
    /// to recover it. Stopping frees the RAM; deleting frees nothing the user
    /// asked to give up. Deletion stays an explicit action (`delete`,
    /// `delete_all_for_project`).
    pub fn reap(&self, idle_secs: i64) -> Result<Vec<String>, String> {
        let vms = self.list_all()?;
        let idle = std::time::Duration::from_secs(idle_secs.max(1) as u64);
        let mut reaped: Vec<String> = Vec::new();
        for vm in vms {
            if vm.status != "running" || vm.env == "production" {
                continue;
            }
            let Ok(_operation) = vm_operation(&self.pool, vm.project_id, &vm.env) else {
                continue;
            };
            let current = match self.lookup_by_id(&vm.id) {
                Ok(current) => current,
                Err(error) => {
                    log::warn!("Vibe reaper: could not reload VM {}: {error}", vm.id);
                    continue;
                }
            };
            if current.status != "running" || current.updated_at != vm.updated_at {
                continue;
            }
            let Some(_idle_stop) = super::activity::claim_idle_stop(&vm.container_name, idle) else {
                continue;
            };
            let observed = self.provider_state(&vm.container_name);
            match idle_reap_action(&current.status, &current.env, true, &observed) {
                IdleReapAction::Stop => match self.stop_observed(current) {
                    Ok(_) => reaped.push(format!("{} (idle, stopped)", vm.container_name)),
                    Err(e) => {
                        log::error!("Vibe reaper: idle-stop {} failed: {e}", vm.container_name)
                    }
                },
                IdleReapAction::Reconcile => {
                    if let Err(error) = self.reconcile_snapshot(current, observed) {
                        log::warn!("Vibe reaper: could not reconcile VM {}: {error}", vm.id);
                    }
                }
                IdleReapAction::Skip => {}
            }
        }
        Ok(reaped)
    }
}
