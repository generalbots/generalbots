//! #4512 — durable VM cleanup for explicit and project deletion.
//!
//! A VM is only reported removed after the provider confirms it is gone (or
//! positively reports it absent), or when the durable row proves provisioning
//! was never attempted. Before touching the provider, the owned identity is
//! recorded in `vm_cleanup_jobs`; the VM row and that job survive provider
//! failures, restarts and project metadata deletion so a retry only removes
//! the outstanding owned resource.

use std::collections::HashSet;

use super::lifecycle_model::{cleanup_container_owner_conflict, cleanup_record_conflict};
use super::cleanup_jobs::{CleanupJob, CleanupTarget};
use super::deletion_types::{
    failure_for, safe_error, CleanupOutcome, VmCleanupFailure, VmCleanupPhase, VmDeleteReport,
};
use super::recovery::{vm_operation, ProviderState};
use super::*;

impl VmLifecycle {
    fn fail_cleanup(
        &self,
        target: &CleanupTarget,
        phase: VmCleanupPhase,
        error: String,
    ) -> VmCleanupFailure {
        let failure = failure_for(target, phase, &error);
        if let Err(record_error) = self.mark_cleanup_failure(target.vm_id, failure.phase, &failure.message) {
            log::warn!(
                "Vibe VM delete: could not record cleanup failure for {}: {record_error}",
                target.container_name
            );
        }
        failure
    }

    fn perform_cleanup(&self, target: &CleanupTarget) -> Result<CleanupOutcome, VmCleanupFailure> {
        if let Err(error) = self.set_cleanup_phase(target.vm_id, VmCleanupPhase::Check.as_str()) {
            return Err(self.fail_cleanup(target, VmCleanupPhase::Record, error));
        }
        let inst = match self.find_vm(target.vm_id) {
            Ok(value) => value,
            Err(error) => return Err(self.fail_cleanup(target, VmCleanupPhase::Record, error)),
        };
        if let Some(inst) = &inst {
            if cleanup_record_conflict(
                inst.project_id.as_bytes(),
                &inst.container_name,
                target.project_id.as_bytes(),
                &target.container_name,
            ) {
                return Err(self.fail_cleanup(
                    target,
                    VmCleanupPhase::Ownership,
                    "VM ownership record does not match the requested deletion".to_string(),
                ));
            }
        }
        match self.lookup_by_container_name(&target.container_name) {
            Ok(Some(owner))
                if cleanup_container_owner_conflict(
                    owner.id.as_bytes(),
                    owner.project_id.as_bytes(),
                    target.vm_id.as_bytes(),
                    target.project_id.as_bytes(),
                ) =>
            {
                return Err(self.fail_cleanup(
                    target,
                    VmCleanupPhase::Ownership,
                    "container name belongs to another VM record".to_string(),
                ));
            }
            Ok(_) => {}
            Err(error) => return Err(self.fail_cleanup(target, VmCleanupPhase::Record, error)),
        }
        let (state, marker) = match self.target_observation(&target.container_name) {
            Ok(value) => value,
            Err(error) => return Err(self.fail_cleanup(target, VmCleanupPhase::Check, error)),
        };
        // A retained row proves our intent, but a provider may have reused
        // the name. Only the provider's matching VM identifier can authorize
        // stopping or deleting a present instance.
        let verify_owner = |marker: Option<&str>| {
            super::lifecycle_model::verify_cleanup_owner(marker, &target.vm_id.to_string())
                .map_err(|reason| self.fail_cleanup(target, VmCleanupPhase::Ownership, reason.into()))
        };
        if !matches!(state, ProviderState::Missing) {
            verify_owner(marker.as_deref())?;
        }
        match state {
            ProviderState::Missing => {
                if let Err(error) = self.finish_cleanup(target.vm_id) {
                    return Err(self.fail_cleanup(target, VmCleanupPhase::Record, error));
                }
                return Ok(CleanupOutcome::VerifiedAbsent);
            }
            ProviderState::Running => {
                if let Err(error) = self.set_cleanup_phase(target.vm_id, VmCleanupPhase::Stop.as_str()) {
                    return Err(self.fail_cleanup(target, VmCleanupPhase::Record, error));
                }
                match inst {
                    Some(inst) => {
                        if let Err(error) = self.stop_observed(inst) {
                            return Err(self.fail_cleanup(target, VmCleanupPhase::Stop, error));
                        }
                    }
                    None => {
                        if let Err(error) = self.linux_stop(&target.container_name) {
                            return Err(self.fail_cleanup(target, VmCleanupPhase::Stop, error));
                        }
                        match self.target_observation(&target.container_name) {
                            Ok((ProviderState::Stopped, _)) => {}
                            Ok((ProviderState::Missing, _)) => {
                                if let Err(error) = self.finish_cleanup(target.vm_id) {
                                    return Err(
                                        self.fail_cleanup(target, VmCleanupPhase::Record, error)
                                    );
                                }
                                return Ok(CleanupOutcome::VerifiedAbsent);
                            }
                            Ok(_) => {
                                return Err(self.fail_cleanup(
                                    target,
                                    VmCleanupPhase::Stop,
                                    "The VM provider did not confirm that the instance stopped"
                                        .to_string(),
                                ));
                            }
                            Err(error) => {
                                return Err(self.fail_cleanup(target, VmCleanupPhase::Stop, error));
                            }
                        }
                    }
                }
                // Stopping may take time. Refuse a replacement that appeared
                // while the stop was in progress.
                match self.target_observation(&target.container_name) {
                    Ok((ProviderState::Stopped, marker)) => verify_owner(marker.as_deref())?,
                    Ok((ProviderState::Missing, _)) => {
                        self.finish_cleanup(target.vm_id)
                            .map_err(|e| self.fail_cleanup(target, VmCleanupPhase::Record, e))?;
                        return Ok(CleanupOutcome::VerifiedAbsent);
                    }
                    Ok((ProviderState::Running, _)) => {
                        return Err(self.fail_cleanup(target, VmCleanupPhase::Stop,
                            "VM restarted during cleanup".into()));
                    }
                    Err(e) => return Err(self.fail_cleanup(target, VmCleanupPhase::Check, e)),
                }
            }
            ProviderState::Stopped => {}
        }
        if let Err(error) = self.set_cleanup_phase(target.vm_id, VmCleanupPhase::Delete.as_str()) {
            return Err(self.fail_cleanup(target, VmCleanupPhase::Record, error));
        }
        if let Err(error) = self.linux_delete(&target.container_name) {
            return Err(self.fail_cleanup(target, VmCleanupPhase::Delete, error));
        }
        if let Err(error) = self.set_cleanup_phase(target.vm_id, VmCleanupPhase::Confirm.as_str()) {
            return Err(self.fail_cleanup(target, VmCleanupPhase::Record, error));
        }
        match self.target_observation(&target.container_name) {
            Ok((ProviderState::Missing, _)) => {
                if let Err(error) = self.finish_cleanup(target.vm_id) {
                    return Err(self.fail_cleanup(target, VmCleanupPhase::Record, error));
                }
                Ok(CleanupOutcome::ConfirmedRemoved)
            }
            Ok(_) => Err(self.fail_cleanup(
                target,
                VmCleanupPhase::Confirm,
                "The VM provider did not confirm that the instance was removed".to_string(),
            )),
            Err(error) => Err(self.fail_cleanup(target, VmCleanupPhase::Confirm, error)),
        }
    }

    fn run_job_locked(&self, job: &CleanupJob, report: &mut VmDeleteReport) {
        let target = CleanupTarget::from_job(job);
        match self.perform_cleanup(&target) {
            Ok(outcome) => outcome.record(report),
            Err(failure) => report.pending.push(failure),
        }
    }

    fn delete_vm_into_report(
        &self,
        vm_id: Uuid,
        report: &mut VmDeleteReport,
    ) -> Result<(), String> {
        let inst = match self.find_vm(vm_id)? {
            Some(inst) => inst,
            None => {
                if let Some(job) = self.lookup_cleanup_job(vm_id)? {
                    let _operation = vm_operation(&self.pool, job.project_id, &job.env).map_err(|error| {
                        format!(
                            "VM cleanup pending at {}: {error}",
                            VmCleanupPhase::Check.as_str()
                        )
                    })?;
                    self.run_job_locked(&job, report);
                    return Ok(());
                }
                return Err(format!("vm lookup: VM {vm_id} not found"));
            }
        };
        let _operation = vm_operation(&self.pool, inst.project_id, &inst.env).map_err(|error| {
            format!(
                "VM cleanup pending at {}: {error}",
                VmCleanupPhase::Check.as_str()
            )
        })?;
        let current = match self.find_vm(vm_id)? {
            Some(current) => current,
            None => {
                if let Some(job) = self.lookup_cleanup_job(vm_id)? {
                    self.run_job_locked(&job, report);
                    return Ok(());
                }
                return Err(format!("vm lookup: VM {vm_id} not found"));
            }
        };
        if let Some(job) = self.lookup_cleanup_job(vm_id)? {
            self.run_job_locked(&job, report);
            return Ok(());
        }
        if !self.vm_provision_attempted(vm_id)? {
            match self.finish_cleanup(vm_id) {
                Ok(()) => report.never_provisioned += 1,
                Err(error) => {
                    let target = CleanupTarget::from_instance(&current);
                    report
                        .pending
                        .push(failure_for(&target, VmCleanupPhase::Record, &error));
                }
            }
            return Ok(());
        }
        let target = CleanupTarget::from_instance(&current);
        if let Err(error) = self.ensure_cleanup_job(&target) {
            report
                .pending
                .push(failure_for(&target, VmCleanupPhase::Record, &error));
            return Ok(());
        }
        match self.perform_cleanup(&target) {
            Ok(outcome) => outcome.record(report),
            Err(failure) => report.pending.push(failure),
        }
        Ok(())
    }

    pub fn delete(&self, vm_id: Uuid) -> Result<(), String> {
        let mut report = VmDeleteReport::default();
        self.delete_vm_into_report(vm_id, &mut report)?;
        match report.error_message() {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    /// Cleanup every VM owned by a project, retaining durable ownership on any
    /// unconfirmed provider result. Confirmed cleanups are counted only after
    /// provider confirmation or verified absence; known never-provisioned rows
    /// are settled separately without contacting the provider.
    pub fn delete_all_for_project_report(
        &self,
        project_id: Uuid,
    ) -> Result<VmDeleteReport, String> {
        let mut report = VmDeleteReport::default();
        let mut seen = HashSet::new();
        for job in self.query_cleanup_jobs(Some(project_id))? {
            seen.insert(job.vm_id);
            let Ok(_operation) = vm_operation(&self.pool, job.project_id, &job.env) else {
                report.pending.push(VmCleanupFailure {
                    vm_id: job.vm_id,
                    container_name: job.container_name.clone(),
                    phase: VmCleanupPhase::Check.as_str(),
                    message: safe_error(
                        "A VM operation is already in progress. Try again when it finishes.",
                    ),
                });
                continue;
            };
            let current = match self.lookup_cleanup_job(job.vm_id) {
                Ok(Some(current)) => current,
                Ok(None) => job,
                Err(error) => {
                    report.pending.push(VmCleanupFailure {
                        vm_id: job.vm_id,
                        container_name: job.container_name.clone(),
                        phase: VmCleanupPhase::Record.as_str(),
                        message: safe_error(&error),
                    });
                    continue;
                }
            };
            self.run_job_locked(&current, &mut report);
        }
        for vm in self.list(project_id)? {
            if seen.contains(&vm.id) {
                continue;
            }
            let _operation = match vm_operation(&self.pool, vm.project_id, &vm.env) {
                Ok(guard) => guard,
                Err(error) => {
                    report.pending.push(VmCleanupFailure {
                        vm_id: vm.id,
                        container_name: vm.container_name.clone(),
                        phase: VmCleanupPhase::Check.as_str(),
                        message: safe_error(&error),
                    });
                    continue;
                }
            };
            let job = match self.lookup_cleanup_job(vm.id) {
                Ok(job) => job,
                Err(error) => {
                    report.pending.push(VmCleanupFailure {
                        vm_id: vm.id,
                        container_name: vm.container_name.clone(),
                        phase: VmCleanupPhase::Record.as_str(),
                        message: safe_error(&error),
                    });
                    continue;
                }
            };
            if let Some(job) = job {
                self.run_job_locked(&job, &mut report);
                continue;
            }
            match self.vm_provision_attempted(vm.id) {
                Ok(false) => match self.finish_cleanup(vm.id) {
                    Ok(()) => report.never_provisioned += 1,
                    Err(error) => {
                        let target = CleanupTarget::from_instance(&vm);
                        report
                            .pending
                            .push(failure_for(&target, VmCleanupPhase::Record, &error));
                    }
                },
                Ok(true) => {
                    let target = CleanupTarget::from_instance(&vm);
                    if let Err(error) = self.ensure_cleanup_job(&target) {
                        report.pending.push(failure_for(
                            &target,
                            VmCleanupPhase::Record,
                            &error,
                        ));
                        continue;
                    }
                    match self.perform_cleanup(&target) {
                        Ok(outcome) => outcome.record(&mut report),
                        Err(failure) => report.pending.push(failure),
                    }
                }
                Err(error) => {
                    let target = CleanupTarget::from_instance(&vm);
                    report
                        .pending
                        .push(failure_for(&target, VmCleanupPhase::Record, &error));
                }
            }
        }
        Ok(report)
    }

    pub fn delete_all_for_project(&self, project_id: Uuid) -> Result<usize, String> {
        let report = self.delete_all_for_project_report(project_id)?;
        match report.error_message() {
            Some(error) => Err(error),
            None => Ok(report.settled()),
        }
    }

    /// Retry durable cleanup jobs at boot/periodically and after provider
    /// recovery. Rows and jobs stay intact until confirmed deletion.
    pub fn reap_pending_deletions(&self) -> Result<Vec<String>, String> {
        let jobs = self.query_cleanup_jobs(None)?;
        let mut cleaned = Vec::new();
        for job in jobs {
            let Ok(_operation) = vm_operation(&self.pool, job.project_id, &job.env) else {
                continue;
            };
            let target = CleanupTarget::from_job(&job);
            match self.perform_cleanup(&target) {
                Ok(outcome) => {
                    let label = match outcome {
                        CleanupOutcome::ConfirmedRemoved => "removed",
                        CleanupOutcome::VerifiedAbsent => "already absent",
                    };
                    log::info!(
                        "Vibe VM cleanup retry: {} ({label}, phase {})",
                        job.container_name,
                        job.phase
                    );
                    cleaned.push(job.container_name);
                }
                Err(failure) => log::warn!(
                    "Vibe VM cleanup retry: {} still pending at {}: {}",
                    failure.container_name,
                    failure.phase,
                    failure.message
                ),
            }
        }
        Ok(cleaned)
    }
}
