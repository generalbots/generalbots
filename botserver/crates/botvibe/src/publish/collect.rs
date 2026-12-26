//! `publish::collect` — split per #1443 (AGENTS.md 450-line rule).

use super::*;
use super::budget::{
    check_payload_budget, format_payload_diagnostics, publish_source_budget, static_site_budget,
    BudgetViolation, PayloadFile, PayloadFileMeta, PublishBudget,
};
use std::path::PathBuf;

pub(crate) const PUBLISH_DEFAULT_ENV: &str = "production";

pub fn publish_project_tool() -> ToolHandler {
    Arc::new(|args: Value, state: &dyn VibeState| {
        let pool = state.db_pool().clone();
        let args = args.clone();
        Box::pin(publish_project(args, pool))
    })
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn api_base() -> String {
    crate::settings::api_base_url()
}

fn excluded_dir(name: &str) -> bool {
    // Only source ships — skip VCS and heavy build/artifact directories.
    matches!(
        name,
        ".git" | ".forgejo" | "node_modules" | "target" | "dist" | ".next" | "build"
    )
}

struct ScannedFile {
    meta: PayloadFileMeta,
    path: PathBuf,
}

fn scan_payload_tree(
    dir: &Path,
    root: &Path,
    publish_root: Option<&str>,
    out: &mut Vec<ScannedFile>,
) -> Result<(), String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("read_dir {dir:?}: {e}"))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("read_dir entry: {e}"))?;
        let file_type = entry
            .file_type()
            .map_err(|e| format!("read_dir file type: {e}"))?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let rel = path
            .strip_prefix(root)
            .map_err(|e| format!("strip prefix: {e}"))?;
        let rel_native = rel.to_string_lossy().replace('\\', "/");
        // #3635 — a cloned repository may commit `docs -> /etc`; publish must
        // never read through a symlink out of the workspace. Check symlinks
        // before excluded_dir so a symlink named e.g. `dist` under the
        // publish root is still rejected rather than silently skipped.
        if file_type.is_symlink() {
            if let Some(root_dir) = publish_root {
                let under_root = rel_native == root_dir
                    || rel_native.starts_with(&format!("{root_dir}/"));
                if under_root {
                    return Err(format!(
                        "publish_root '{root_dir}' contains a symlink entry: {rel_native}"
                    ));
                }
            }
            continue;
        }
        if excluded_dir(&name) {
            continue;
        }
        if file_type.is_dir() {
            scan_payload_tree(&path, root, publish_root, out)?;
            continue;
        }
        if !file_type.is_file() {
            continue;
        }
        let rel = match crate::deploy_source::strip_publish_root(&rel_native, publish_root) {
            Ok(Some(rel)) => rel,
            Ok(None) => continue,
            Err(e) => {
                log::warn!("Vibe publish: skipping {rel_native}: {e}");
                continue;
            }
        };
        let bytes = entry
            .metadata()
            .map_err(|e| format!("metadata {rel}: {e}"))?
            .len();
        out.push(ScannedFile {
            meta: PayloadFileMeta { path: rel, bytes },
            path,
        });
    }
    Ok(())
}

pub(crate) fn validate_publish_root_dir(
    dir: &Path,
    root: &str,
    key: &str,
) -> Result<PathBuf, String> {
    let mut selected = dir.to_path_buf();
    for part in root.split('/') {
        selected.push(part);
        let meta = std::fs::symlink_metadata(&selected)
            .map_err(|e| format!("publish_root '{root}' not found in workspace '{key}': {e}"))?;
        if meta.file_type().is_symlink() {
            return Err(format!(
                "publish_root '{root}' must be a directory, not a symlink"
            ));
        }
        if !meta.is_dir() {
            return Err(format!("publish_root '{root}' is not a directory"));
        }
    }
    Ok(selected)
}

fn scan_workspace_candidates(
    project: &Project,
    publish_root: Option<&str>,
) -> Result<Option<(String, Vec<ScannedFile>)>, String> {
    let candidates = [
        VmLifecycle::project_slug(&project.name),
        project.id.to_string(),
    ];
    for key in candidates {
        let dir = harness::workspace_root().join(&key);
        if !dir.is_dir() {
            continue;
        }
        let walk_dir = match publish_root {
            Some(root) => validate_publish_root_dir(&dir, root, &key)?,
            None => dir.clone(),
        };
        let mut scanned = Vec::new();
        scan_payload_tree(&walk_dir, &dir, publish_root, &mut scanned)?;
        if scanned.is_empty() {
            continue;
        }
        return Ok(Some((key, scanned)));
    }
    Ok(None)
}

fn read_scanned_payload(scanned: &[ScannedFile]) -> Vec<PayloadFile> {
    let mut out = Vec::with_capacity(scanned.len());
    for file in scanned {
        match std::fs::read(&file.path) {
            Ok(content) => out.push(PayloadFile {
                path: file.meta.path.clone(),
                content,
            }),
            Err(e) => log::warn!("Vibe publish: skip unreadable file {}: {e}", file.meta.path),
        }
    }
    out
}

fn workspace_budget_error(violation: &BudgetViolation, metas: &[PayloadFileMeta]) -> String {
    let diagnostics = format_payload_diagnostics(metas);
    match violation {
        BudgetViolation::TooManyFiles { count, limit } => format!(
            "workspace has {count} files; the limit is {limit} — trim the workspace or publish to a VM; {diagnostics}"
        ),
        BudgetViolation::FileTooLarge {
            path,
            bytes,
            limit,
        } => format!(
            "workspace file '{path}' is {bytes} bytes; the per-file limit is {limit}; {diagnostics}"
        ),
        BudgetViolation::TotalTooLarge { limit, .. } => {
            format!("workspace exceeds publish size budget ({limit} bytes); {diagnostics}")
        }
    }
}

/// Walk a workspace directory into the JSON-shaped payload used by the
/// deployment API, enforcing the source/app budget and optional publish_root.
pub(crate) fn walk_workspace(
    dir: &Path,
    root: &Path,
    publish_root: Option<&str>,
    out: &mut Vec<Value>,
    total_bytes: &mut u64,
) -> Result<(), String> {
    let mut scanned = Vec::new();
    scan_payload_tree(dir, root, publish_root, &mut scanned)?;
    let metas: Vec<PayloadFileMeta> = scanned.iter().map(|file| file.meta.clone()).collect();
    if let Err(violation) = check_payload_budget(&metas, publish_source_budget()) {
        return Err(workspace_budget_error(&violation, &metas));
    }
    let mut read_total = 0u64;
    for file in scanned {
        match std::fs::read(&file.path) {
            Ok(bytes) => {
                read_total = read_total.saturating_add(bytes.len() as u64);
                out.push(serde_json::json!({ "path": file.meta.path, "content": bytes }));
            }
            Err(e) => log::warn!("Vibe publish: skip unreadable file {}: {e}", file.meta.path),
        }
    }
    *total_bytes = read_total;
    Ok(())
}

/// Walk one project workspace into raw payload files, enforcing `budget`.
pub(crate) fn collect_workspace_payload(
    project: &Project,
    budget: PublishBudget,
) -> Result<Vec<PayloadFile>, String> {
    let publish_root = crate::deploy_source::project_publish_root(project)?;
    let Some((key, scanned)) = scan_workspace_candidates(project, publish_root.as_deref())? else {
        log::warn!(
            "Vibe publish: no workspace files found for project '{}' — deploying empty repo",
            project.name
        );
        return Ok(Vec::new());
    };
    let metas: Vec<PayloadFileMeta> = scanned.iter().map(|file| file.meta.clone()).collect();
    if let Err(violation) = check_payload_budget(&metas, budget) {
        return Err(workspace_budget_error(&violation, &metas));
    }
    let out = read_scanned_payload(&scanned);
    let total_bytes = out
        .iter()
        .fold(0u64, |total, file| total.saturating_add(file.content.len() as u64));
    log::info!(
        "Vibe publish: packaged {} files ({total_bytes} bytes) from workspace '{key}'",
        out.len()
    );
    Ok(out)
}

/// Lightweight marker entries (path only, no content) used by Run to decide
/// whether an empty vibe-owned website workspace needs seeding before the
/// proxy deploy materializes the real payload with the site budget.
pub(crate) fn probe_workspace_files(project: &Project) -> Result<Vec<Value>, String> {
    // #4516 — git-backed website Run/Deploy materializes the committed HEAD
    // through `deploy_source`; never probe the dirty worktree here. A deleted
    // publish_root or an uncommitted symlink in the agent workspace must not
    // block Run nor trigger starter seeding for an imported/GitHub checkout.
    if crate::deploy_source::is_git_backed(&project.source_control) {
        return Ok(Vec::new());
    }
    let publish_root = crate::deploy_source::project_publish_root(project)?;
    let Some((_, scanned)) = scan_workspace_candidates(project, publish_root.as_deref())? else {
        return Ok(Vec::new());
    };
    match scanned.first() {
        Some(file) => Ok(vec![serde_json::json!({ "path": file.meta.path })]),
        None => Ok(Vec::new()),
    }
}

pub(crate) fn site_workspace_budget() -> PublishBudget {
    static_site_budget()
}

pub(crate) async fn publish_project(args: Value, pool: crate::types::DbPool) -> VibeToolResult {
    let started = std::time::Instant::now();
    match do_publish(args, pool).await {
        Ok(data) => VibeToolResult {
            success: true,
            data,
            error: None,
            latency_ms: started.elapsed().as_millis() as u64,
        },
        Err(e) => VibeToolResult {
            success: false,
            data: Value::Null,
            error: Some(e),
            latency_ms: started.elapsed().as_millis() as u64,
        },
    }
}
