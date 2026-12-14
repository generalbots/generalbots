//! #3589 — bounded retention for Vibe's record families.
//!
//! A Vibe project owns three record families that must expire together:
//!
//! * **primary** — `vm_backups` rows (`backups::retention`);
//! * **copies** — exported `{tag}-{env}.tar.gz` files, disposed by
//!   `Backups::purge_project` / `Backups::apply_retention`;
//! * **derived** — the deployment history appended to
//!   `vibe_projects.payload.deployments` by `ProjectRegistry::append_deployment`.
//!
//! The deployment history is derived from the publish/rollback events and used
//! to live forever, so a project that deployed daily grew without bound. It is
//! now trimmed to the newest [`MAX_DEPLOYMENT_RECORDS`] entries in the same
//! atomic UPDATE that appends, which keeps the rollback target (the previous
//! entry) available even at the cap.

/// Newest deployment records kept per project. The limit must stay above 1:
/// `publish/rollback` defaults to the previous entry (`index = 1`).
pub const MAX_DEPLOYMENT_RECORDS: usize = 200;

/// Number of entries a history of `total` records discards at the cap.
pub fn discarded_records(total: usize, keep: usize) -> usize {
    total.saturating_sub(keep)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_deployment_cap_keeps_a_rollback_target() {
        assert!(
            MAX_DEPLOYMENT_RECORDS > 1,
            "rollback needs the previous entry"
        );
        assert!(
            MAX_DEPLOYMENT_RECORDS >= 30,
            "a month of daily deploys must fit"
        );
    }

    #[test]
    fn discarded_records_never_underflows() {
        assert_eq!(discarded_records(0, 10), 0);
        assert_eq!(discarded_records(9, 10), 0);
        assert_eq!(discarded_records(12, 10), 2);
    }
}
