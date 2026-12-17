//! Per-deploy snapshot branch helper for git-backed Vibe projects.

use crate::harness::cmd::run;
use crate::harness::ensure_workspace;
use crate::projects::Project;
use crate::vm_lifecycle::VmLifecycle;
use log::info;

/// Create a per-deploy snapshot branch `release/deploy-<ts>` pointing at the
/// current HEAD (the deployed version being replaced), without checking it
/// out — the working tree and running app stay put. Returns the branch name
/// or `None` when there is nothing committed yet.
pub fn snapshot_deploy_branch(project: &Project) -> Result<Option<String>, String> {
    if !crate::deploy_source::is_git_backed(&project.source_control) {
        return Ok(None);
    }
    // Path-injection guard (same canonical workspace slug as
    // ensure_git_repo/ensure_github_clone).
    let cwd = ensure_workspace(&VmLifecycle::project_slug(&project.name))?;
    if !cwd.join(".git").exists() {
        return Ok(None);
    }
    let head = match run(
        "git",
        &["rev-parse".to_string(), "HEAD".to_string()],
        &cwd,
        15,
    ) {
        Ok(out) if out.exit_code == Some(0) => out.stdout.trim().to_string(),
        Ok(_) => return Ok(None),
        Err(e) => {
            log::warn!("Vibe git-mode {}: rev-parse HEAD: {e}", project.name);
            return Ok(None);
        }
    };
    if head.is_empty() {
        return Ok(None);
    }
    let ts = chrono::Utc::now().format("%Y%m%d-%H%M%S").to_string();
    let branch = format!("release/deploy-{ts}");
    let created = match run(
        "git",
        &["branch".to_string(), branch.clone(), head.clone()],
        &cwd,
        15,
    ) {
        Ok(out) => out.exit_code == Some(0),
        Err(e) => {
            log::warn!("Vibe git-mode {}: create snapshot branch: {e}", project.name);
            false
        }
    };
    if created {
        info!("Vibe git-mode {}: snapshot branch {branch}", project.name);
        Ok(Some(branch))
    } else {
        // Branch with that exact timestamp already exists; it is fine.
        Ok(None)
    }
}
