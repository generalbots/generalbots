//! Offline Rust botcheck regression for issue #4512:
//! Vibe VM cleanup must only report removal after provider confirmation or
//! verified absence, keep durable ownership for idempotent retry across
//! provider failure/unavailability and restarts, and return a safe pending
//! phase to the project delete flow.

use std::fs;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(
        source.contains(needle),
        "missing {label}: expected {needle:?}"
    );
}

fn absent(source: &str, needle: &str, label: &str) {
    assert!(
        !source.contains(needle),
        "unexpected {label}: {needle:?}"
    );
}

fn section<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    let begin = source
        .find(start)
        .unwrap_or_else(|| panic!("missing section start: {start}"));
    let rest = &source[begin..];
    let finish = rest
        .find(end)
        .unwrap_or_else(|| panic!("missing section end: {end}"));
    &rest[..finish]
}

#[test]
fn cleanup_counts_only_confirmed_absence_or_provider_confirmed_removal() {
    let deletion = read("botserver/crates/botvibe/src/vm_lifecycle/deletion.rs");
    let types = read("botserver/crates/botvibe/src/vm_lifecycle/deletion_types.rs");
    let cleanup_jobs = read("botserver/crates/botvibe/src/vm_lifecycle/cleanup_jobs.rs");
    let lifecycle = read("botserver/crates/botvibe/src/vm_lifecycle/lifecycle.rs");
    let reap = read("botserver/crates/botvibe/src/vm_lifecycle/reap.rs");

    contains(
        &types,
        "pub confirmed_removed: usize",
        "confirmed provider removals are tracked separately",
    );
    contains(
        &types,
        "pub verified_absent: usize",
        "verified missing resources are tracked separately",
    );
    contains(
        &types,
        "pub never_provisioned: usize",
        "never-provisioned instances are handled separately",
    );
    contains(
        &types,
        "self.confirmed_removed + self.verified_absent + self.never_provisioned",
        "settled count excludes pending failures",
    );

    let perform = section(&deletion, "fn perform_cleanup", "fn run_job_locked");
    contains(
        &perform,
        "ProviderState::Missing =>",
        "absent provider state is verified before counting removal",
    );
    contains(
        &perform,
        "Ok(CleanupOutcome::VerifiedAbsent)",
        "confirmed absence settles without a provider delete",
    );
    contains(
        &perform,
        "VmCleanupPhase::Delete.as_str()",
        "delete phase is durably recorded before provider delete",
    );
    contains(
        &perform,
        "self.linux_delete(&target.container_name)",
        "provider delete is attempted for present instances",
    );
    contains(
        &perform,
        "VmCleanupPhase::Confirm.as_str()",
        "post-delete confirmation is recorded",
    );
    let delete_at = perform
        .find("self.linux_delete(&target.container_name)")
        .unwrap_or(0);
    let confirm_at = perform
        .find("VmCleanupPhase::Confirm.as_str()")
        .unwrap_or(0);
    let removed_at = perform
        .find("Ok(CleanupOutcome::ConfirmedRemoved)")
        .unwrap_or(0);
    assert!(
        delete_at > 0 && delete_at < confirm_at && confirm_at < removed_at,
        "confirmed removal must follow provider delete and state confirmation"
    );
    contains(
        &perform,
        "The VM provider did not confirm that the instance was removed",
        "unconfirmed delete never reports success",
    );
    contains(
        &cleanup_jobs,
        "SELECT provision_attempted FROM vm_instances",
        "provisioning provenance is read before contacting the provider",
    );
    contains(
        &lifecycle,
        "ALTER TABLE vm_instances ADD COLUMN IF NOT EXISTS provision_attempted BOOLEAN NOT NULL DEFAULT TRUE",
        "legacy rows conservatively require provider verification",
    );
    contains(
        &reap,
        "provision_attempted, created_at, updated_at",
        "new VM rows persist a provisioning provenance column",
    );
    contains(
        &reap,
        "'created', $6, $7, FALSE, NOW(), NOW()",
        "fresh rows start known-never-provisioned",
    );
    let provision_at = reap
        .find("self.mark_provision_attempted(inst.id)?;")
        .unwrap_or(0);
    let create_at = reap
        .find("self.provision_container(&inst.container_name, &inst.tier, inst.id)?;")
        .unwrap_or(0);
    assert!(
        provision_at > 0 && create_at > provision_at,
        "provisioning intent must be durable before any provider create/start"
    );
    contains(
        &deletion,
        "if !self.vm_provision_attempted(vm_id)?",
        "known never-provisioned rows settle without provider contact",
    );
}

#[test]
fn provider_failure_and_unavailability_keep_durable_ownership_for_retry() {
    let deletion = read("botserver/crates/botvibe/src/vm_lifecycle/deletion.rs");
    let cleanup_jobs = read("botserver/crates/botvibe/src/vm_lifecycle/cleanup_jobs.rs");
    let linux = read("botserver/crates/botvibe/src/vm_incus/linux.rs");
    let routes = read("botserver/src/vibe/configure_vibe_routes.rs");

    contains(
        &cleanup_jobs,
        "CREATE TABLE IF NOT EXISTS vm_cleanup_jobs",
        "durable cleanup ownership table exists",
    );
    contains(
        &cleanup_jobs,
        "vm_id UUID PRIMARY KEY",
        "cleanup job retains exact VM ownership identity",
    );
    contains(
        &cleanup_jobs,
        "container_name VARCHAR(255) NOT NULL",
        "owned container name is stored rather than recomputed",
    );
    absent(
        &cleanup_jobs,
        "REFERENCES vibe_projects",
        "cleanup ownership must not cascade with project metadata",
    );
    contains(
        &cleanup_jobs,
        "DELETE FROM vm_instances WHERE id = $1",
        "VM row is retired only on successful settled cleanup",
    );
    contains(
        &cleanup_jobs,
        "DELETE FROM vm_cleanup_jobs WHERE vm_id = $1",
        "cleanup job is retired with the owned VM row",
    );
    contains(
        &cleanup_jobs,
        "conn.transaction",
        "row and cleanup job are finalized in one transaction",
    );

    let perform = section(&deletion, "fn perform_cleanup", "fn run_job_locked");
    contains(
        &perform,
        "VmCleanupPhase::Check",
        "provider check failures persist a safe phase",
    );
    contains(
        &perform,
        "VmCleanupPhase::Stop",
        "stop failures persist a safe phase",
    );
    contains(
        &perform,
        "provider instance belongs to another owner",
        "provider ownership marker prevents deleting an unrelated reused container",
    );
    contains(
        &perform,
        "provider instance has no ownership proof",
        "retry without a registry row requires provider ownership proof",
    );
    contains(
        &perform,
        "container name belongs to another VM record",
        "registry ownership conflict refuses unrelated deletion",
    );
    contains(
        &linux,
        "user.vibe.vm_id={vm_id}",
        "new containers carry a durable owner identity beyond their display name",
    );
    contains(
        &deletion,
        "fn reap_pending_deletions",
        "pending cleanup jobs can be retried after restart/provider recovery",
    );
    contains(
        &routes,
        "lifecycle.reap_pending_deletions()",
        "boot/periodic reaper retries durable cleanup jobs",
    );
    let reap_start = routes
        .find("tokio::spawn")
        .unwrap_or(0);
    let retry_at = routes
        .find("lifecycle.reap_pending_deletions()")
        .unwrap_or(0);
    let sweep_at = routes
        .find("run(\"boot sweep\")")
        .unwrap_or(0);
    assert!(
        reap_start > 0 && retry_at > reap_start && retry_at < sweep_at,
        "cleanup retry must run on boot and on the periodic reaper loop"
    );
    absent(
        &deletion,
        "delete_all_for_project(&self, project_id: Uuid) -> Result<usize, String> {\n        let vms = self.list(project_id)?;",
        "old bulk path that stopped at the first unconfirmed VM is gone",
    );
}

#[test]
fn partial_bulk_success_and_single_delete_return_accurate_pending_outcomes() {
    let deletion = read("botserver/crates/botvibe/src/vm_lifecycle/deletion.rs");
    let reap = read("botserver/crates/botvibe/src/vm_lifecycle/reap.rs");
    let types = read("botserver/crates/botvibe/src/vm_lifecycle/deletion_types.rs");

    contains(
        &deletion,
        "pub fn delete_all_for_project_report",
        "bulk deletion exposes structured per-instance outcomes",
    );
    let bulk = section(
        &deletion,
        "pub fn delete_all_for_project_report",
        "pub fn delete_all_for_project(",
    );
    contains(
        &bulk,
        "for job in self.query_cleanup_jobs(Some(project_id))?",
        "bulk retry processes durable jobs even without a VM row",
    );
    contains(
        &bulk,
        "for vm in self.list(project_id)?",
        "bulk continues after an unconfirmed instance",
    );
    contains(
        &bulk,
        "report.pending.push",
        "failed instances are retained as pending",
    );
    contains(
        &bulk,
        "outcome.record(&mut report)",
        "confirmed instances are counted independently of pending ones",
    );
    absent(
        &bulk,
        "self.delete(vm.id)?;",
        "bulk deletion must not abort at the first provider failure",
    );
    contains(
        &deletion,
        "Ok(report.settled())",
        "compatibility API returns settled count only when complete",
    );
    contains(
        &types,
        "VM cleanup pending at {}: {}",
        "pending error includes the safe failed phase",
    );

    let single = section(&deletion, "fn delete_vm_into_report", "pub fn delete(");
    contains(
        &single,
        "self.ensure_cleanup_job(&target)",
        "single-VM delete records durable cleanup intent before provider work",
    );
    contains(
        &single,
        "self.perform_cleanup(&target)",
        "single-VM delete uses the same confirmed cleanup path",
    );
    contains(
        &deletion,
        "pub fn delete(&self, vm_id: Uuid) -> Result<(), String>",
        "single-VM delete API remains available",
    );
    contains(
        &deletion,
        "match report.error_message()",
        "single-VM delete reports pending/provider errors instead of success",
    );
    absent(
        &reap,
        "DELETE FROM vm_instances",
        "reap.rs must not remove VM rows outside confirmed cleanup",
    );
}

#[test]
fn confirmed_cleanup_projects_deleted_placement_for_single_bulk_and_retry() {
    let deletion = read("botserver/crates/botvibe/src/vm_lifecycle/deletion.rs");
    let cleanup_jobs = read("botserver/crates/botvibe/src/vm_lifecycle/cleanup_jobs.rs");
    let placement_sync = read("botserver/crates/botvibe/src/placement_sync.rs");

    let finish = section(&cleanup_jobs, "pub(super) fn finish_cleanup", "pub(super) fn target_observation");
    let find_at = finish.find("let deleted = self.find_vm(vm_id)?").unwrap_or(0);
    let row_delete_at = finish
        .find("DELETE FROM vm_instances WHERE id = $1")
        .unwrap_or(0);
    let job_delete_at = finish
        .find("DELETE FROM vm_cleanup_jobs WHERE vm_id = $1")
        .unwrap_or(0);
    let commit_at = finish
        .find("result.map_err(|e| format!(\"finish vm cleanup: {e}\"))?;")
        .unwrap_or(0);
    let sync_at = finish
        .find("crate::placement_sync::sync_vm_placement(&self.pool, &inst, \"deleted\")")
        .unwrap_or(0);
    assert!(
        find_at > 0
            && row_delete_at > find_at
            && job_delete_at > row_delete_at
            && commit_at > job_delete_at
            && sync_at > commit_at,
        "confirmed cleanup must capture identity, retire row/job atomically, then project deleted placement"
    );
    contains(
        &placement_sync,
        "\"deleted\" => (\"deleted\", \"stopped\")",
        "deleted placement uses terminal desired/observed states",
    );

    let single = section(&deletion, "pub fn delete(&self, vm_id: Uuid)", "pub fn delete_all_for_project_report");
    absent(
        &single,
        "sync_vm_placement",
        "single-VM delete relies on the shared finish_cleanup projection instead of syncing twice",
    );
    contains(
        &deletion,
        "match self.finish_cleanup(vm_id)",
        "single-VM cleanup finalizes through the shared confirmed path",
    );
    contains(&deletion, "match self.finish_cleanup(vm.id)", "bulk cleanup confirms each VM");
    contains(&deletion, "if let Err(error) = self.finish_cleanup(target.vm_id)", "retry handles finalization failure");
    contains(&deletion, "VmCleanupPhase::Record, &error", "persist failures remain pending");
}

