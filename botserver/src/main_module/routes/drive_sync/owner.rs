//! #3630 — the single ownership policy for Drive sync jobs.
//!
//! Jobs live in one process-wide `jobs.json`, so every entry point has to apply
//! the same rule: a job is visible only when it records a non-empty owner and
//! that owner is the verified caller. A legacy job written before `owner_id`
//! existed is visible to nobody. The background scheduler is the one caller
//! without a request identity; it acts for the stored owner of an already-owned
//! job and never for a legacy one.
//!
//! The helpers are pure so the policy is testable without a database, a running
//! server or a Drive store. The tests also read the handlers as source, so a
//! new mutating path cannot quietly skip the gate.

use super::SyncJob;

/// A caller may see a job only when both identities are non-empty and equal.
/// An empty caller id (unauthenticated/guest edge) never matches.
pub(super) fn visible_to(job: &SyncJob, owner: &str) -> bool {
    !owner.is_empty() && !job.owner_id.is_empty() && job.owner_id == owner
}

/// The list/status view. It consumes the loaded vector so a caller cannot keep
/// foreign jobs in memory by ignoring the returned value.
pub(super) fn visible_jobs(mut jobs: Vec<SyncJob>, owner: &str) -> Vec<SyncJob> {
    jobs.retain(|job| visible_to(job, owner));
    jobs
}

/// Resolve a job id for a request caller. Matching the id alone is never
/// enough: the job must also be visible to that caller.
pub(super) fn owned_index(jobs: &[SyncJob], id: &str, owner: &str) -> Option<usize> {
    jobs.iter()
        .position(|job| job.id == id && visible_to(job, owner))
}

/// Whether a run may proceed. A request (`Some(caller)`) must match the stored
/// owner; the scheduler (`None`) acts for the stored owner but still refuses a
/// legacy job with no owner at all.
pub(super) fn runnable_by(job: &SyncJob, caller: Option<&str>) -> bool {
    if job.owner_id.is_empty() {
        return false;
    }
    match caller {
        Some(owner) => !owner.is_empty() && owner == job.owner_id,
        None => true,
    }
}

/// Delete only when the id belongs to the caller. Returns whether anything was
/// removed; a foreign or legacy job is left untouched.
pub(super) fn remove_owned(jobs: &mut Vec<SyncJob>, id: &str, owner: &str) -> bool {
    let before = jobs.len();
    jobs.retain(|job| job.id != id || !visible_to(job, owner));
    jobs.len() != before
}

#[cfg(test)]
mod tests {
    use super::{owned_index, remove_owned, runnable_by, visible_jobs, visible_to};
    use crate::main_module::routes::drive_sync::SyncJob;

    fn job(id: &str, owner: &str) -> SyncJob {
        SyncJob {
            id: id.to_string(),
            owner_id: owner.to_string(),
            name: format!("job-{id}"),
            local_path: "/home/user/local".to_string(),
            drive_path: "/home/user/Drive/local".to_string(),
            direction: "push".to_string(),
            interval_minutes: 0,
            enabled: true,
            last_run: None,
            last_status: "idle".to_string(),
            last_error: None,
            last_summary: None,
            last_duration_ms: None,
            conflicts: Vec::new(),
        }
    }

    #[test]
    fn foreign_owner_cannot_list_run_delete_or_resolve_even_by_id() {
        let owner = "11111111-1111-1111-1111-111111111111";
        let attacker = "22222222-2222-2222-2222-222222222222";
        let jobs = vec![
            job("owned-by-owner", owner),
            job("legacy-without-owner", ""),
        ];

        // List/status: a foreign or legacy job is absent for the attacker.
        let listed = visible_jobs(jobs.clone(), attacker);
        assert!(listed.is_empty());

        // Run/resolve/update: the id matches but ownership does not.
        assert!(owned_index(&jobs, "owned-by-owner", attacker).is_none());
        assert!(!runnable_by(&jobs[0], Some(attacker)));
        assert!(!runnable_by(&jobs[1], Some(attacker)));

        // Delete: the job stays in the store and the call reports not-found.
        let mut after_delete = jobs.clone();
        assert!(!remove_owned(&mut after_delete, "owned-by-owner", attacker));
        assert_eq!(after_delete.len(), 2);
        assert!(after_delete
            .iter()
            .any(|stored| stored.id == "owned-by-owner"));
    }

    #[test]
    fn the_recorded_owner_keeps_every_capability() {
        let owner = "33333333-3333-3333-3333-333333333333";
        let jobs = vec![job("mine", owner), job("legacy", "")];

        assert!(visible_to(&jobs[0], owner));
        assert_eq!(visible_jobs(jobs.clone(), owner).len(), 1);
        assert_eq!(owned_index(&jobs, "mine", owner), Some(0));
        assert!(runnable_by(&jobs[0], Some(owner)));

        let mut after_delete = jobs.clone();
        assert!(remove_owned(&mut after_delete, "mine", owner));
        assert_eq!(after_delete.len(), 1);
        assert_eq!(after_delete[0].id, "legacy");
    }

    #[test]
    fn the_scheduler_acts_for_owned_jobs_but_never_a_legacy_job() {
        let jobs = vec![job("mine", "owner"), job("legacy", "")];
        assert!(runnable_by(&jobs[0], None));
        assert!(!runnable_by(&jobs[1], None));
    }

    #[test]
    fn an_empty_caller_matches_nothing() {
        let jobs = vec![job("mine", "owner"), job("also-empty", "")];
        assert!(visible_jobs(jobs.clone(), "").is_empty());
        assert!(owned_index(&jobs, "mine", "").is_none());
        assert!(owned_index(&jobs, "also-empty", "").is_none());
        assert!(!runnable_by(&jobs[0], Some("")));
    }

    /// Static, DB-free guard: fail the build if a mutating handler or the
    /// background entry point loses the shared ownership gate.
    #[test]
    fn every_entry_point_uses_the_shared_owner_gate() {
        let handlers = include_str!("handlers.rs");
        assert!(
            handlers.contains("owner::visible_jobs"),
            "list_jobs must filter through owner::visible_jobs"
        );
        assert!(
            handlers.matches("owner::owned_index").count() >= 2,
            "update and list_conflicts must resolve through owner::owned_index"
        );
        assert!(
            handlers.contains("owner::remove_owned"),
            "delete_job must delete through owner::remove_owned"
        );
        assert!(
            handlers.contains("owner_id: owner.clone()"),
            "create_job must stamp the verified caller as owner"
        );
        assert!(
            handlers.contains("run_job_blocking("),
            "run_job must keep delegating to the gated runner"
        );

        let module = include_str!("mod.rs");
        assert!(
            module.contains("owner::visible_jobs"),
            "status_snapshot must filter through owner::visible_jobs"
        );
        assert!(
            module.contains("owner::owned_index"),
            "resolve_blocking must resolve through owner::owned_index"
        );
        assert!(
            module.contains("owner::runnable_by"),
            "run_job_blocking must use owner::runnable_by"
        );
    }
}
