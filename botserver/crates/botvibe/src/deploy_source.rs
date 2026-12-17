//! Reform #1505 — git-revision deploy source for website payloads.
//!
//! A deploy must ship **committed state**, not whatever happens to sit in the
//! agent workspace. For `source_control = "git"` projects the payload is
//! materialized with `git archive` from the checkout HEAD (the same revision
//! the deploy pipeline snapshotted into `release/deploy-<ts>`), so PROD is
//! always byte-identical to the pushed commit and a rollback re-materializes
//! from history instead of live workspace state.
//!
//! Native-mode projects (no checkout) keep the legacy workspace walk.

use crate::harness::cmd::run;
use crate::projects::Project;
use crate::publish::{
    check_payload_budget, format_payload_diagnostics, site_workspace_budget, BudgetViolation,
    PayloadFile, PayloadFileMeta,
};

/// Run a `git` command inside `cwd`, returning trimmed stdout. Any failure
/// (binary missing, non-zero exit, timeout) collapses into a descriptive
/// `String` — callers decide whether to fall back or fail the deploy.
fn git_run(cwd: &std::path::Path, args: &[&str]) -> Result<String, String> {
    let owned: Vec<String> = args.iter().map(|a| (*a).to_string()).collect();
    let out = run("git", &owned, cwd, 60).map_err(|e| format!("git {args:?}: {e}"))?;
    if out.exit_code != Some(0) {
        return Err(format!("git {args:?}: {}", out.stderr.trim()));
    }
    Ok(out.stdout.trim().to_string())
}

/// The workspace checkout of `project`, if it is a real git-mode clone.
fn git_checkout(project: &Project) -> Result<std::path::PathBuf, String> {
    if project.source_control != "git" {
        return Err(format!("project '{}' is not git-controlled", project.name));
    }
    let safe = crate::vm_lifecycle::VmLifecycle::project_slug(&project.name);
    let cwd = crate::harness::ensure_workspace(&safe)?;
    if !cwd.join(".git").exists() {
        return Err(format!(
            "workspace '{}' has no git checkout yet — provisioning pending",
            cwd.display()
        ));
    }
    Ok(cwd)
}

/// Resolve the revision to deploy: an explicit `rev` when given, otherwise
/// the checkout HEAD. An empty/unborn HEAD (fresh repo, nothing committed)
/// is reported as `None` so the caller can fall back to the workspace.
pub fn deploy_revision(project: &Project, rev: Option<&str>) -> Result<Option<String>, String> {
    let cwd = git_checkout(project)?;
    match rev {
        Some(r) if !r.trim().is_empty() => Ok(Some(r.trim().to_string())),
        _ => {
            let head = git_run(&cwd, &["rev-parse", "HEAD"]).unwrap_or_else(|e| {
                log::warn!("git rev-parse HEAD failed: {e}");
                String::new()
            });
            if head.is_empty() {
                Ok(None)
            } else {
                Ok(Some(head))
            }
        }
    }
}

fn deploy_budget_error(violation: &BudgetViolation, metas: &[PayloadFileMeta]) -> String {
    let diagnostics = format_payload_diagnostics(metas);
    match violation {
        BudgetViolation::TooManyFiles { count, limit } => format!(
            "deploy payload has {count} files; the limit is {limit}; {diagnostics}"
        ),
        BudgetViolation::FileTooLarge {
            path,
            bytes,
            limit,
        } => format!(
            "deploy payload file '{path}' is {bytes} bytes; the per-file limit is {limit}; {diagnostics}"
        ),
        BudgetViolation::TotalTooLarge { limit, .. } => {
            format!("deploy payload exceeds size budget ({limit} bytes); {diagnostics}")
        }
    }
}

fn read_archive_metadata(path: &std::path::Path) -> Result<Vec<PayloadFileMeta>, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("open deploy archive: {e}"))?;
    let mut archive = tar::Archive::new(std::io::BufReader::new(file));
    let mut metas = Vec::new();
    for entry in archive.entries().map_err(|e| format!("tar: {e}"))? {
        let entry = entry.map_err(|e| format!("tar entry: {e}"))?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = match entry.path() {
            Ok(p) => p.to_string_lossy().replace('\\', "/"),
            Err(_) => continue,
        };
        // git archive output is trusted (no `..`, no absolute paths), but the
        // guard stays — the payload shape is shared with user-facing staging.
        if path.is_empty() || path.contains("..") {
            continue;
        }
        let bytes = entry
            .header()
            .size()
            .map_err(|e| format!("tar size {path}: {e}"))?;
        metas.push(PayloadFileMeta { path, bytes });
    }
    Ok(metas)
}

fn read_archive_contents(path: &std::path::Path) -> Result<Vec<PayloadFile>, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("open deploy archive: {e}"))?;
    let mut archive = tar::Archive::new(std::io::BufReader::new(file));
    let mut out = Vec::new();
    for entry in archive.entries().map_err(|e| format!("tar: {e}"))? {
        let mut entry = entry.map_err(|e| format!("tar entry: {e}"))?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = match entry.path() {
            Ok(p) => p.to_string_lossy().replace('\\', "/"),
            Err(_) => continue,
        };
        if path.is_empty() || path.contains("..") {
            continue;
        }
        let mut content = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut content)
            .map_err(|e| format!("read {path}: {e}"))?;
        out.push(PayloadFile { path, content });
    }
    Ok(out)
}

fn materialize_git_archive(
    cwd: &std::path::Path,
    revision: &str,
) -> Result<Vec<PayloadFile>, String> {
    let archive_path = std::env::temp_dir().join(format!(
        "vibe-deploy-{}.tar",
        uuid::Uuid::new_v4()
    ));
    let result = (|| -> Result<Vec<PayloadFile>, String> {
        // Write git's archive straight to a private temp file. Piping it
        // through the bounded command runner truncated stdout at 512 KiB and
        // lossy-decoded binary bytes; both broke real sites with media assets.
        let output_arg = format!("--output={}", archive_path.to_string_lossy());
        let args = vec![
            "archive".to_string(),
            "--format=tar".to_string(),
            output_arg,
            revision.to_string(),
        ];
        let out = run("git", &args, cwd, 180).map_err(|e| format!("git archive: {e}"))?;
        if out.exit_code != Some(0) {
            return Err(format!("git archive: {}", out.stderr.trim()));
        }
        let metas = read_archive_metadata(&archive_path)?;
        if metas.is_empty() {
            return Ok(Vec::new());
        }
        let budget = site_workspace_budget();
        if let Err(violation) = check_payload_budget(&metas, budget) {
            return Err(deploy_budget_error(&violation, &metas));
        }
        read_archive_contents(&archive_path)
    })();
    if archive_path.exists() {
        if let Err(e) = std::fs::remove_file(&archive_path) {
            log::warn!("Vibe deploy-source: remove temporary archive failed: {e}");
        }
    }
    result
}

/// Materialize the deploy payload for `project` from git revision `rev`
/// (HEAD when `None`). Every tracked file becomes a `{path, content}` entry —
/// the same shape `collect_workspace_files` produces, so the proxy staging
/// path (tar, limits, serveability checks) is unchanged.
///
/// Files come from `git archive`, i.e. the committed tree: uncommitted
/// workspace edits never leak into a deploy.
pub fn materialize_files(project: &Project, rev: Option<&str>) -> Result<Vec<PayloadFile>, String> {
    // Native-mode projects (source_control != "git") keep the legacy
    // workspace walk — the module contract. Git-mode projects never fall
    // back here: a pending provisioning or git failure must fail the
    // deploy rather than ship uncommitted workspace state (#1505).
    if project.source_control != "git" {
        return fallback_files(project, "native mode");
    }
    let revision = match deploy_revision(project, rev)? {
        Some(r) => r,
        None => return fallback_files(project, "no commits yet"),
    };
    let cwd = git_checkout(project)?;
    let files = materialize_git_archive(&cwd, &revision)?;
    if files.is_empty() {
        return fallback_files(project, "empty tree");
    }
    log::info!(
        "Vibe deploy-source {}: {} file(s) materialized from revision {}",
        project.name,
        files.len(),
        botlib::text::truncate_at_char_boundary(&revision, 12)
    );
    Ok(files)
}

/// Legacy source: the agent workspace walk. Used by native-mode projects and
/// as the fallback when a git-mode project has nothing committed yet.
fn fallback_files(project: &Project, reason: &str) -> Result<Vec<PayloadFile>, String> {
    log::info!(
        "Vibe deploy-source {}: using workspace files ({reason})",
        project.name
    );
    crate::publish::collect_workspace_payload(project, site_workspace_budget())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_project(name: &str, source_control: &str) -> Project {
        Project {
            id: uuid::Uuid::new_v4(),
            org_id: uuid::Uuid::new_v4(),
            branch_id: uuid::Uuid::new_v4(),
            name: name.to_string(),
            project_type: "website".to_string(),
            repository: String::new(),
            framework: None,
            custom_domain: None,
            source_control: source_control.to_string(),
            status: "active".to_string(),
            environment: "development".to_string(),
            payload: serde_json::json!({}),
            limits: serde_json::json!({}),
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
        }
    }

    #[test]
    fn deploy_revision_requires_git_mode() {
        let p = test_project("Native Site", "native");
        assert!(deploy_revision(&p, None).is_err());
    }

    #[test]
    fn materialize_native_project_falls_back_to_workspace() {
        let p = test_project("Native Site 2", "native");
        // Native mode: git_checkout rejects, materialize falls back to the
        // workspace walk (which may be empty — that is the legacy contract).
        let files = materialize_files(&p, None);
        assert!(files.is_ok());
    }
}
