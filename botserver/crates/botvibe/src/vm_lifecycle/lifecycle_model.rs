//! Pure VM lifecycle decisions shared by the runtime and offline regressions.
//!
//! Kept free of database, Incus and serialization dependencies so the
//! botcheck regression can include this file directly and exercise the same
//! transition, cleanup, conflict, stop and Terminal refusal rules (#4473).

use std::sync::{Mutex, MutexGuard, OnceLock};

pub const VM_OPERATION_BUSY: &str =
    "A VM operation is already in progress. Try again when it finishes.";

pub const MISSING_INSTANCE_ERROR: &str =
    "The VM instance is missing from the provider. Run the project to recover it.";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProviderState {
    Running,
    Stopped,
    Missing,
}

pub fn classify_instance_status(status: Option<&str>) -> Result<ProviderState, String> {
    match status {
        Some(value) if value.eq_ignore_ascii_case("running") => Ok(ProviderState::Running),
        Some(value) if value.eq_ignore_ascii_case("stopped") => Ok(ProviderState::Stopped),
        _ => Err("The VM provider did not confirm a running or stopped state".to_string()),
    }
}

/// Stable 64-bit key shared by every process (FNV-1a over project + env).
pub fn operation_key(project_id: &[u8], env: &str) -> i64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in project_id.iter().chain(env.as_bytes()) {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash as i64
}

/// Process-local fail-fast exclusion slot for one operation key.
pub fn try_lock_local(key: i64) -> Result<MutexGuard<'static, ()>, String> {
    const SLOTS: usize = 128;
    static LOCAL_LOCKS: OnceLock<[Mutex<()>; SLOTS]> = OnceLock::new();
    let slot = (key as u64 as usize) % SLOTS;
    LOCAL_LOCKS.get_or_init(|| std::array::from_fn(|_| Mutex::new(())))[slot]
        .try_lock()
        .map_err(|_| VM_OPERATION_BUSY.to_string())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReconcileTransition {
    Keep,
    Set {
        status: &'static str,
        error: Option<String>,
    },
}

/// A failed row keeps its latest safe error until the provider confirms
/// recovery (running), while missing, stopped and unavailable stay distinct.
pub fn reconcile_transition(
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

/// A Run starts only from the exact snapshot and running state prepared
/// under the lifecycle lock. A stop or another change makes the Run stale.
pub fn startup_conflict(same_updated_at: bool, current_status: &str) -> bool {
    !same_updated_at || current_status != "running"
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopPlan {
    /// Provider already confirms stopped; no provider stop call is needed.
    AlreadyStopped,
    /// Provider confirms running; stop it and require post-stop confirmation.
    StopAndConfirm,
    /// Missing or unavailable; reconcile only and never mark stopped.
    Reconcile,
}

pub fn stop_plan(observed: &Result<ProviderState, String>) -> StopPlan {
    match observed {
        Ok(ProviderState::Stopped) => StopPlan::AlreadyStopped,
        Ok(ProviderState::Running) => StopPlan::StopAndConfirm,
        _ => StopPlan::Reconcile,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FailedProvisionProbe {
    /// The instance existed before this attempt; leave it for reconciliation.
    Skip,
    /// A first-provision instance exists after the failure; delete it.
    Delete,
    /// The provider confirms the partial instance is already gone.
    Absent,
    /// The provider could not be inspected; surface the unresolved cleanup.
    Unresolved(String),
}

pub fn failed_provision_probe(
    existed_before: bool,
    present: Result<bool, String>,
) -> FailedProvisionProbe {
    if existed_before {
        return FailedProvisionProbe::Skip;
    }
    match present {
        Ok(true) => FailedProvisionProbe::Delete,
        Ok(false) => FailedProvisionProbe::Absent,
        Err(error) => FailedProvisionProbe::Unresolved(error),
    }
}

/// Surfaces an unresolved first-provision cleanup so a failed Run never looks
/// like a clean, retryable provisioning failure while an owned VM still exists.
pub fn partial_cleanup_failure(original: &str, cleanup: &str) -> String {
    format!("{original} The partial VM cleanup is unresolved: {cleanup}")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdleReapAction {
    Skip,
    Reconcile,
    Stop,
}

/// Automatic idle stops apply only to confirmed running, eligible
/// nonproduction rows. Non-running/missing observations reconcile instead of
/// stopping, and the failure reason stays intact.
pub fn idle_reap_action(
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageSampleAction {
    Skip,
    ConfirmRunning,
    Reconcile,
}

pub fn usage_sample_action(
    status: &str,
    observed: &Result<ProviderState, String>,
) -> UsageSampleAction {
    if status != "running" {
        return UsageSampleAction::Skip;
    }
    match observed {
        Ok(ProviderState::Running) => UsageSampleAction::ConfirmRunning,
        _ => UsageSampleAction::Reconcile,
    }
}

/// Cleanup ownership guards: another project's record, a different container
/// or another VM owning the same container name is refused.
pub fn cleanup_record_conflict(
    instance_project_id: &[u8],
    instance_container: &str,
    target_project_id: &[u8],
    target_container: &str,
) -> bool {
    instance_project_id != target_project_id || instance_container != target_container
}

pub fn cleanup_container_owner_conflict(
    owner_vm_id: &[u8],
    owner_project_id: &[u8],
    target_vm_id: &[u8],
    target_project_id: &[u8],
) -> bool {
    owner_vm_id != target_vm_id || owner_project_id != target_project_id
}

/// A display name can be recycled even while an old registry row survives.
pub fn verify_cleanup_owner(marker: Option<&str>, expected: &str) -> Result<(), &'static str> {
    match marker {
        Some(value) if value == expected => Ok(()),
        Some(_) => Err("provider instance belongs to another owner"),
        None => Err("provider instance has no ownership proof"),
    }
}

#[cfg(test)]
mod cleanup_owner_tests {
    use super::verify_cleanup_owner;

    #[test]
    fn only_matching_provider_identity_authorizes_cleanup() {
        assert!(verify_cleanup_owner(Some("original"), "original").is_ok());
        assert!(verify_cleanup_owner(Some("replacement"), "original").is_err());
        assert!(verify_cleanup_owner(None, "original").is_err());
    }
}
