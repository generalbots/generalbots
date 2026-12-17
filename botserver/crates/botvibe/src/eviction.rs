//! Project cap policy — a branch keeps at most
//! [`MAX_PROJECTS_PER_KIND`](crate::settings::MAX_PROJECTS_PER_KIND) projects of
//! each kind (bot / website / custom) unless its `vibe_policy` record says
//! otherwise (#3246).
//!
//! `#2570` — reaching the cap REFUSES the new project. It used to satisfy the
//! cap by deleting the oldest project of the same kind on that branch, wiping
//! its Incus VMs, published site, domains, databases and workspace without the
//! owner being asked; a project that a user left alone for a while could vanish
//! between visits. A cap is a limit on growth, not a licence to destroy data, so
//! the user now gets an explicit error and deletes something themselves.
//!
//! Asset cleanup still exists for the paths that genuinely delete (explicit
//! project delete, branch delete); it is best-effort and logged.

use std::sync::Arc;

use uuid::Uuid;

use crate::projects::{Project, ProjectRegistry};
use crate::types::DbPool;
use crate::vm_lifecycle::VmLifecycle;

/// Code default for the cap (#3246: never read from the environment, so a stray
/// `VIBE_MAX_PROJECTS_PER_KIND` cannot raise the disk guard).
pub fn max_projects_per_kind() -> usize {
    crate::settings::MAX_PROJECTS_PER_KIND.max(1)
}

/// Effective cap for one branch: its `vibe_policy` record when it has one,
/// otherwise [`max_projects_per_kind`].
pub fn cap_for_branch(pool: &DbPool, branch_id: Uuid) -> usize {
    crate::policy::load(pool, branch_id)
        .max_projects_per_kind
        .max(1)
}

/// Delete every asset owned by a project (best-effort, errors returned as
/// strings for the caller to log). Shared by explicit DELETE and eviction.
/// Steps: Incus VMs (rows + containers) → published proxy site (purge) →
/// bound project_domains (Caddy routes + rows) → on-disk workspace directory.
pub async fn delete_project_assets(p: &Project, lifecycle: &VmLifecycle) -> Vec<String> {
    let mut errors = Vec::new();

    // 1. Cascade-delete the project's VMs (rows + Incus containers).
    if let Err(e) = lifecycle.delete_all_for_project(p.id) {
        errors.push(format!("vm cleanup: {e}"));
    }

    // 1b. #3589 — dispose of the project's backup records AND their exported
    //     tarball copies. Without this the `vm_backups` rows and the encrypted
    //     VM images stayed on disk after the project was gone.
    match crate::backups::Backups::new(lifecycle.pool().clone()).purge_project(p.id) {
        Ok(removed) if removed > 0 => {
            let project_id = p.id;
            log::info!("Vibe: disposed {removed} backup record(s) for {project_id}");
        }
        Ok(_) => {}
        Err(e) => errors.push(format!("backup disposal: {e}")),
    }

    // 2. Unpublish + purge the published proxy site, if any (removes payload,
    //    systemd unit for python sites, Caddy route and release history).
    let slug = crate::proxy_sites::site_slug(&p.name, p.branch_id);
    if !slug.is_empty() {
        if let Err(e) = crate::proxy_sites::unpublish_site(&slug, true).await {
            errors.push(format!("site unpublish: {e}"));
        }
    }

    // 2b. Unbind every domain binding for the project (Caddy route removal
    //     via the admin API + project_domains row delete). VM-deployed sites
    //     have no proxy payload dir, so the site unpublish above cannot
    //     remove their routes — without this step the deleted project's
    //     domain keeps answering (502) and the row lingers forever.
    let domains = crate::domains::ProjectDomains::new(lifecycle.pool().clone());
    match domains.list(p.id) {
        Ok(binds) => {
            for bind in binds {
                if let Err(e) = domains.unbind(bind.id).await {
                    errors.push(format!("domain unbind {}: {e}", bind.domain));
                }
            }
        }
        Err(e) => errors.push(format!("domain list: {e}")),
    }

    // 2c. #1386 — drop the project's per-environment databases (public +
    //     `_dev` twin). Best-effort: failures are reported, not fatal.
    for e in crate::project_db::drop_project_databases(lifecycle.pool(), p.branch_id, &p.name) {
        errors.push(format!("database drop: {e}"));
    }

    // 2d. Remove the project's persisted runs (and their telemetry) so the
    //     Knowledge Graph — which aggregates `vibe_runs` when no project is
    //     selected — never renders ghost nodes for a deleted project.
    if let Err(e) = crate::run_store::delete_runs_for_project(lifecycle.pool(), p.id) {
        errors.push(format!("run history cleanup: {e}"));
    }

    // 3. Remove the workspace directory (the disk leak — it can hold node_modules,
    //    venvs and build output for the whole project lifetime).
    let key = VmLifecycle::project_slug(&p.name);
    if !key.is_empty() && !key.contains("..") && !key.contains('/') {
        let dir = crate::harness::workspace_root().join(&key);
        match tokio::fs::remove_dir_all(&dir).await {
            Ok(_) => log::info!("Vibe: removed workspace dir {}", dir.display()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => errors.push(format!("workspace removal {}: {e}", dir.display())),
        }
    }

    errors
}

/// Refuse a new `project_type` project on `branch_id` once the branch already
/// holds its effective cap (`vibe_policy` record or the code default, `#2570`).
///
/// Runs before the insert, so the branch is allowed to hold exactly `cap`
/// projects: a newcomer is the `cap + 1`-th and gets a message naming the cap
/// and the kind, which the projects pane can show as-is.
pub fn enforce_project_cap(
    registry: &ProjectRegistry,
    branch_id: Uuid,
    project_type: &str,
) -> Result<(), String> {
    let cap = cap_for_branch(registry.pool(), branch_id);
    let query = crate::projects::ListProjectsQuery {
        branch_id: Some(branch_id),
        project_type: Some(project_type.to_string()),
        status: None,
        limit: Some(500),
        offset: None,
        all_branches: false,
    };
    let existing = registry.list(&query)?;
    if existing.len() >= cap {
        return Err(format!(
            "this workspace already has {count} {project_type} project(s), the limit is {cap}; delete one to create another",
            count = existing.len()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cap_is_a_policy_constant() {
        // #3246 — the cap is never read from the environment: setting the old
        // variable cannot raise the disk guard.
        std::env::set_var("VIBE_MAX_PROJECTS_PER_KIND", "9");
        let cap = max_projects_per_kind();
        std::env::remove_var("VIBE_MAX_PROJECTS_PER_KIND");
        assert_eq!(cap, crate::settings::MAX_PROJECTS_PER_KIND);
        assert!(cap >= 1, "cap never below 1");
    }
}
