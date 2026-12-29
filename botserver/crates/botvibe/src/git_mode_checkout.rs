//! #4522 — large-repository checkout policy for Vibe imports.
//!
//! Keeps external clone/import deadlines configurable and long enough for
//! large repositories, supports an explicit shallow-clone path, and reports
//! timeout/size failures with elapsed time and partial checkout stats instead
//! of a generic checkout error. The workspace and partial temp clone are kept
//! on failure so retry can resume safely under the #3927 adoption rule.

use crate::harness::cmd::{run, GuardError};
use botlib::security::redact::redact_url_userinfo;
use std::path::Path;
use std::time::Instant;

pub(super) const DEFAULT_CLONE_TIMEOUT_SECS: u64 = 1800;
pub(super) const DEFAULT_IMPORT_PUSH_TIMEOUT_SECS: u64 = 1800;
pub(super) const MIN_CLONE_TIMEOUT_SECS: u64 = 60;
pub(super) const MAX_CLONE_TIMEOUT_SECS: u64 = 86_400;
pub(super) const MAX_CLONE_DEPTH: u32 = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CheckoutOptions {
    pub(super) clone_timeout_secs: u64,
    pub(super) import_push_timeout_secs: u64,
    pub(super) clone_depth: Option<u32>,
}

impl CheckoutOptions {
    pub(super) fn from_project(project: &crate::projects::Project) -> Self {
        let payload = &project.payload;
        let clone_timeout_secs = payload
            .get("clone_timeout_secs")
            .and_then(serde_json::Value::as_u64)
            .map(|secs| secs.clamp(MIN_CLONE_TIMEOUT_SECS, MAX_CLONE_TIMEOUT_SECS))
            .unwrap_or(DEFAULT_CLONE_TIMEOUT_SECS);
        let import_push_timeout_secs = payload
            .get("import_push_timeout_secs")
            .and_then(serde_json::Value::as_u64)
            .map(|secs| secs.clamp(MIN_CLONE_TIMEOUT_SECS, MAX_CLONE_TIMEOUT_SECS))
            .unwrap_or(DEFAULT_IMPORT_PUSH_TIMEOUT_SECS);
        let clone_depth = payload
            .get("clone_depth")
            .and_then(serde_json::Value::as_u64)
            .map(|depth| depth.clamp(1, MAX_CLONE_DEPTH as u64) as u32)
            .or_else(|| {
                (payload.get("shallow_clone").and_then(serde_json::Value::as_bool) == Some(true))
                    .then_some(1)
            });
        Self {
            clone_timeout_secs,
            import_push_timeout_secs,
            clone_depth,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct DirStats {
    pub(super) bytes: u64,
    pub(super) files: u64,
}

/// Bounded, symlink-safe size/file count for a partial or complete checkout.
pub(super) fn dir_stats(root: &Path) -> DirStats {
    let mut stats = DirStats::default();
    collect_dir_stats(root, &mut stats, 0);
    stats
}

fn collect_dir_stats(root: &Path, stats: &mut DirStats, depth: usize) {
    if depth > 128 {
        return;
    }
    let entries = match std::fs::read_dir(root) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let meta = match std::fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(_) => continue,
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            collect_dir_stats(&path, stats, depth + 1);
        } else if meta.is_file() {
            stats.files = stats.files.saturating_add(1);
            stats.bytes = stats.bytes.saturating_add(meta.len());
        }
    }
}

pub(super) fn clone_args(clone_url: &str, tmp: &Path, options: CheckoutOptions) -> Vec<String> {
    let mut args = vec!["clone".to_string(), "--quiet".to_string()];
    if let Some(depth) = options.clone_depth {
        args.push(format!("--depth={depth}"));
        args.push("--single-branch".to_string());
    }
    args.push(clone_url.to_string());
    args.push(tmp.to_string_lossy().to_string());
    args
}

pub(super) fn reset_origin_url(cwd: &Path, clone_url: &str, project_name: &str) {
    let args = vec![
        "remote".to_string(),
        "set-url".to_string(),
        "origin".to_string(),
        clone_url.to_string(),
    ];
    match run("git", &args, cwd, 15) {
        Ok(out) if out.exit_code == Some(0) => {}
        Ok(out) => log::warn!(
            "Vibe github-mode {project_name}: reset origin failed: {}",
            redact_url_userinfo(out.stderr.trim())
        ),
        Err(e) => log::warn!(
            "Vibe github-mode {project_name}: reset origin: {}",
            redact_url_userinfo(&e.to_string())
        ),
    }
}

pub(super) fn temp_has_matching_origin(tmp: &Path, clone_url: &str) -> bool {
    if !tmp.join(".git").is_dir() {
        return false;
    }
    let args = vec![
        "-C".to_string(),
        tmp.to_string_lossy().to_string(),
        "remote".to_string(),
        "get-url".to_string(),
        "origin".to_string(),
    ];
    match run("git", &args, tmp, 15) {
        Ok(out) if out.exit_code == Some(0) => out.stdout.trim() == clone_url.trim(),
        _ => false,
    }
}

/// Resume an interrupted clone in the kept temp directory, or return an error
/// so the caller can fall back to a fresh clone. A timeout keeps the partial
/// state and is reported with its elapsed time and size.
pub(super) fn resume_partial_clone(
    tmp: &Path,
    clone_url: &str,
    options: CheckoutOptions,
) -> Result<(), String> {
    let started = Instant::now();
    // An early interruption can leave remote.origin.url but no fetch
    // refspec. Restore tracking before fetching, otherwise only FETCH_HEAD
    // is written and origin/<default> cannot be checked out on retry.
    if options.clone_depth.is_none() {
        let mut args = vec![
            "remote".into(),
            "set-branches".into(),
            "origin".into(),
            "*".into(),
        ];
        // Git exits 1 when there was no previous mapping to replace.
        let mut tracking = run("git", &args, tmp, 15).map_err(|e| e.to_string())?;
        if tracking.exit_code == Some(1) {
            args.insert(2, "--add".into());
            tracking = run("git", &args, tmp, 15).map_err(|e| e.to_string())?;
        }
        if tracking.exit_code != Some(0) {
            return Err(format!("resume tracking: {}", redact_url_userinfo(tracking.stderr.trim())));
        }
    }
    let mut fetch = vec![
        "-C".to_string(),
        tmp.to_string_lossy().to_string(),
        "fetch".to_string(),
        "--force".to_string(),
    ];
    if let Some(depth) = options.clone_depth {
        fetch.push(format!("--depth={depth}"));
    }
    fetch.push("origin".to_string());
    match run("git", &fetch, tmp, options.clone_timeout_secs) {
        Ok(out) if out.exit_code == Some(0) => {}
        Ok(out) => {
            return Err(redact_url_userinfo(&format!(
                "resume fetch failed for {}: {}",
                clone_url,
                out.stderr.trim()
            )))
        }
        Err(GuardError::Timeout) => {
            let stats = dir_stats(tmp);
            return Err(redact_url_userinfo(&clone_timeout_error(
                clone_url,
                started.elapsed().as_secs(),
                options.clone_timeout_secs,
                stats,
            )));
        }
        Err(e) => return Err(redact_url_userinfo(&format!("resume fetch: {e}"))),
    }
    // A clone interrupted before checkout still fetched the objects; recreate
    // the work tree from origin's default branch when HEAD is not usable yet.
    let head = vec![
        "-C".to_string(),
        tmp.to_string_lossy().to_string(),
        "rev-parse".to_string(),
        "--verify".to_string(),
        "HEAD".to_string(),
    ];
    let has_head = run("git", &head, tmp, 15)
        .map(|out| out.exit_code == Some(0))
        .unwrap_or(false);
    if !has_head {
        if let Err(e) = run(
            "git",
            &[
                "-C".to_string(),
                tmp.to_string_lossy().to_string(),
                "remote".to_string(),
                "set-head".to_string(),
                "origin".to_string(),
                "-a".to_string(),
            ],
            tmp,
            30,
        ) {
            log::warn!("Vibe checkout: remote set-head failed while resuming: {e}");
        }
        let default = run(
            "git",
            &[
                "-C".to_string(),
                tmp.to_string_lossy().to_string(),
                "symbolic-ref".to_string(),
                "--short".to_string(),
                "refs/remotes/origin/HEAD".to_string(),
            ],
            tmp,
            15,
        )
        .ok()
        .filter(|out| out.exit_code == Some(0))
        .map(|out| out.stdout.trim().to_string())
        .unwrap_or_else(|| "origin/main".to_string());
        let reference = if default.starts_with("origin/") {
            default
        } else {
            format!("origin/{default}")
        };
        let branch = reference.trim_start_matches("origin/").to_string();
        let checkout = if branch.is_empty() {
            vec![
                "-C".to_string(),
                tmp.to_string_lossy().to_string(),
                "checkout".to_string(),
                "-f".to_string(),
            ]
        } else {
            vec![
                "-C".to_string(),
                tmp.to_string_lossy().to_string(),
                "checkout".to_string(),
                "-f".to_string(),
                "-B".to_string(),
                branch,
                reference,
            ]
        };
        match run("git", &checkout, tmp, options.clone_timeout_secs) {
            Ok(out) if out.exit_code == Some(0) => {}
            Ok(out) => return Err(format!("resume checkout failed: {}", out.stderr.trim())),
            Err(e) => return Err(format!("resume checkout: {e}")),
        }
    }
    let reset = vec![
        "-C".to_string(),
        tmp.to_string_lossy().to_string(),
        "reset".to_string(),
        "--hard".to_string(),
        "HEAD".to_string(),
    ];
    match run("git", &reset, tmp, 120) {
        Ok(out) if out.exit_code == Some(0) => {}
        Ok(out) => return Err(format!("resume reset failed: {}", out.stderr.trim())),
        Err(e) => return Err(format!("resume reset: {e}")),
    }
    if let Err(e) = run(
        "git",
        &[
            "-C".to_string(),
            tmp.to_string_lossy().to_string(),
            "clean".to_string(),
            "-fdx".to_string(),
        ],
        tmp,
        120,
    ) {
        log::warn!("Vibe checkout: clean after resume failed: {e}");
    }
    Ok(())
}

pub(super) fn clone_timeout_error(
    url: &str,
    elapsed_secs: u64,
    timeout_secs: u64,
    partial: DirStats,
) -> String {
    format!(
        "git clone {} timed out after {timeout_secs}s (elapsed {elapsed_secs}s, partial checkout {} bytes in {} files); workspace kept — retry the import to resume",
        redact_url_userinfo(url),
        partial.bytes,
        partial.files
    )
}

pub(super) fn clone_exit_error(
    url: &str,
    elapsed_secs: u64,
    timeout_secs: u64,
    stderr: &str,
    partial: DirStats,
) -> String {
    format!(
        "git clone {} failed after {elapsed_secs}s (timeout {timeout_secs}s, partial checkout {} bytes in {} files): {stderr}",
        redact_url_userinfo(url),
        partial.bytes,
        partial.files
    )
}

pub(super) fn import_push_timeout_error(
    repo: &str,
    elapsed_secs: u64,
    timeout_secs: u64,
    checkout: DirStats,
) -> String {
    format!(
        "import push --all {repo} timed out after {timeout_secs}s (elapsed {elapsed_secs}s, checkout {} bytes in {} files); workspace kept — retry the import",
        checkout.bytes,
        checkout.files
    )
}

pub(super) fn import_push_exit_error(
    repo: &str,
    elapsed_secs: u64,
    timeout_secs: u64,
    stderr: &str,
    checkout: DirStats,
) -> String {
    format!(
        "import push --all {repo} failed after {elapsed_secs}s (timeout {timeout_secs}s, checkout {} bytes in {} files): {stderr}",
        checkout.bytes,
        checkout.files
    )
}

#[cfg(all(test, unix))]
#[path = "git_mode_checkout_tests.rs"]
mod tests;
