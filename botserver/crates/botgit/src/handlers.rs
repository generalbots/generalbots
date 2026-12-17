use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::Json,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use botcore::shared::state::AppState;

use crate::command::run_git;
use crate::commit;
use crate::diff;
use crate::path_guard::{
    ensure_git_path_contained, resolve_repo, validate_git_path, validate_ref_name,
};
use crate::porcelain;

#[derive(Deserialize)]
pub struct GitQuery {
    pub repo: Option<String>,
}

#[derive(Deserialize)]
pub struct GitStatusQuery {
    pub repo: Option<String>,
}

#[derive(Deserialize)]
pub struct TreeQuery {
    pub repo: Option<String>,
    pub path: Option<String>,
}

#[derive(Serialize)]
pub struct GitStatusResponse {
    pub repo: String,
    pub branch: Option<String>,
    pub files: Vec<GitFileStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Serialize)]
pub struct GitFileStatus {
    pub file: String,
    pub status: String,
}

#[derive(Deserialize)]
pub struct CommitRequest {
    pub message: String,
    pub repo: Option<String>,
    /// #1506 — optional pathspec list: commit ONLY these files (GitHub-style
    /// per-file staging). Empty/absent commits everything (legacy behavior).
    #[serde(default)]
    pub files: Vec<String>,
}

#[derive(Serialize)]
pub struct GitTreeEntry {
    pub path: String,
    pub is_dir: bool,
    /// Status letter for changed files: "M" modified, "U" untracked,
    /// "A" added, "D" deleted, "R" renamed; empty when unchanged.
    pub status: String,
}

#[derive(Serialize)]
pub struct GitLogResponse {
    pub repo: String,
    pub commits: Vec<GitLogEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Serialize)]
pub struct GitLogEntry {
    pub hash: String,
    pub message: String,
    pub author: String,
    pub date: String,
}

#[derive(Serialize)]
pub struct GitBranch {
    pub name: String,
    pub current: bool,
}

fn failure_json(operation: &str, error: String) -> Json<serde_json::Value> {
    log::warn!("git {operation} unavailable: {error}");
    Json(serde_json::json!({
        "success": false,
        "status": "failure",
        "error": error,
    }))
}

pub async fn git_status(
    State(_state): State<Arc<AppState>>,
    Query(params): Query<GitStatusQuery>,
) -> Result<Json<GitStatusResponse>, StatusCode> {
    let repo = match resolve_repo(params.repo.as_deref()) {
        Ok(repo) => repo,
        Err(error) => {
            log::warn!("git status unavailable: {error}");
            return Ok(Json(GitStatusResponse {
                repo: String::new(),
                branch: None,
                files: Vec::new(),
                error: Some(error),
            }));
        }
    };
    let branch_out = run_git(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]);
    let branch = branch_out.ok();
    let (files, error) = match porcelain::collect_status(&repo) {
        Ok(entries) => (
            entries
                .into_iter()
                .map(|entry| GitFileStatus {
                    file: entry.path,
                    status: entry.status,
                })
                .collect(),
            None,
        ),
        Err(e) => {
            log::warn!("git status failed for {repo}: {e}");
            (Vec::new(), Some(e))
        }
    };
    Ok(Json(GitStatusResponse {
        repo,
        branch,
        files,
        error,
    }))
}

pub async fn git_diff(
    State(_state): State<Arc<AppState>>,
    Path(file): Path<String>,
    Query(params): Query<GitQuery>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let file = validate_git_path(&file, false).map_err(|error| {
        log::warn!("rejected diff path {file:?}: {error}");
        StatusCode::BAD_REQUEST
    })?;
    let repo = match resolve_repo(params.repo.as_deref()) {
        Ok(repo) => repo,
        Err(error) => {
            log::warn!("git diff unavailable: {error}");
            return Ok(Json(serde_json::json!({
                "file": file,
                "diff": "",
                "state": "error",
                "success": false,
                "error": error,
            })));
        }
    };
    ensure_git_path_contained(&repo, file).map_err(|_| StatusCode::BAD_REQUEST)?;
    let outcome = diff::build_file_diff(&repo, file);
    if let Some(error) = &outcome.error {
        log::warn!("git diff failed for {repo} {file}: {error}");
    }
    let mut body = serde_json::json!({
        "file": file,
        "diff": outcome.diff,
        "state": outcome.state,
    });
    if let Some(error) = outcome.error {
        body["error"] = serde_json::Value::String(error);
    }
    Ok(Json(body))
}

pub async fn git_commit(
    State(_state): State<Arc<AppState>>,
    Json(payload): Json<CommitRequest>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let repo = match resolve_repo(payload.repo.as_deref()) {
        Ok(repo) => repo,
        Err(error) => return Ok(failure_json("commit", error)),
    };
    // #1506 — selected pathspecs stage only those files; empty selects the
    // legacy whole-tree operation. #2862 validates each pathspec before git.
    // #4503 — staging runs in an isolated index and any add failure aborts
    // before commit so unchecked or unrelated staged files are never included.
    let runner = |repo: &str, args: &[&str], env: Option<(&str, &str)>| {
        commit::run_git_command(repo, args, env)
    };
    match commit::commit_request(&repo, &payload.message, &payload.files, &runner) {
        Ok(results) => Ok(Json(serde_json::Value::Object(results))),
        Err(commit::CommitError::InvalidPath(error)) => {
            log::warn!("rejected commit paths for {repo}: {error}");
            Err(StatusCode::BAD_REQUEST)
        }
    }
}

pub async fn git_push(
    State(_state): State<Arc<AppState>>,
    Query(params): Query<GitQuery>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let repo = match resolve_repo(params.repo.as_deref()) {
        Ok(repo) => repo,
        Err(error) => return Ok(failure_json("push", error)),
    };
    let out = run_git(&repo, &["push", "origin", "HEAD"]);
    match out {
        Ok(_) => Ok(Json(serde_json::json!({ "status": "success", "message": "Pushed to origin/HEAD" }))),
        Err(e) => Ok(Json(serde_json::json!({ "status": "failure", "error": e }))),
    }
}

pub async fn git_branches(
    State(_state): State<Arc<AppState>>,
    Query(params): Query<GitQuery>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let repo = match resolve_repo(params.repo.as_deref()) {
        Ok(repo) => repo,
        Err(error) => return Ok(failure_json("branches", error)),
    };
    let current = run_git(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_else(|e| {
        log::warn!("git rev-parse HEAD failed for {repo}: {e}");
        String::new()
    });
    let out = match run_git(&repo, &["branch", "--format=%(refname:short)"]) {
        Ok(out) => out,
        Err(e) => {
            log::warn!("git branch listing failed for {repo}: {e}");
            return Ok(Json(serde_json::json!({
                "success": false,
                "error": e,
                "branches": [],
            })));
        }
    };
    let branches: Vec<GitBranch> = out
        .lines()
        .map(|b| b.trim().to_string())
        .filter(|b| !b.is_empty())
        .map(|b| GitBranch {
            name: b.clone(),
            current: b == current.trim(),
        })
        .collect();
    Ok(Json(serde_json::json!({ "success": true, "branches": branches })))
}

pub async fn git_create_or_switch_branch(
    State(_state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Query(params): Query<GitQuery>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let name = validate_ref_name(&name).map_err(|error| {
        log::warn!("rejected branch name {name:?}: {error}");
        StatusCode::BAD_REQUEST
    })?;
    let repo = match resolve_repo(params.repo.as_deref()) {
        Ok(repo) => repo,
        Err(error) => return Ok(failure_json("branch switch", error)),
    };
    let exists = run_git(&repo, &["rev-parse", "--verify", &format!("refs/heads/{name}")]);
    let cmd: &[&str] = if exists.is_ok() {
        &["checkout", name]
    } else {
        &["checkout", "-B", name]
    };
    let out = run_git(&repo, cmd);
    match out {
        Ok(msg) => Ok(Json(serde_json::json!({ "status": "success", "branch": name, "output": msg.trim() }))),
        Err(e) => Ok(Json(serde_json::json!({ "status": "failure", "error": e }))),
    }
}

pub async fn git_log(
    State(_state): State<Arc<AppState>>,
    Query(params): Query<GitQuery>,
) -> Result<Json<GitLogResponse>, StatusCode> {
    let repo = match resolve_repo(params.repo.as_deref()) {
        Ok(repo) => repo,
        Err(error) => {
            log::warn!("git log unavailable: {error}");
            return Ok(Json(GitLogResponse {
                repo: String::new(),
                commits: Vec::new(),
                error: Some(error),
            }));
        }
    };
    let out = run_git(
        &repo,
        &["log", "-20", "--pretty=format:%H%x00%s%x00%an%x00%ad", "--date=short"],
    );
    let commits: Vec<GitLogEntry> = out
        .unwrap_or_else(|e| {
            log::warn!("git log failed for {repo}: {e}");
            String::new()
        })
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(4, '\x00');
            let hash = parts.next()?.to_string();
            let message = parts.next().unwrap_or("").to_string();
            let author = parts.next().unwrap_or("").to_string();
            let date = parts.next().unwrap_or("").to_string();
            Some(GitLogEntry { hash, message, author, date })
        })
        .collect();
    Ok(Json(GitLogResponse { repo, commits, error: None }))
}

/// #1506 — list a repo subtree with per-entry git status, feeding the
/// GitHub-style tree view. One call returns the whole subtree so the editor
/// renders folders + files without N status round-trips.
/// Query: `?repo=&path=` (path empty = repo root).
pub async fn git_tree(
    State(_state): State<Arc<AppState>>,
    Query(params): Query<TreeQuery>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let repo = match resolve_repo(params.repo.as_deref()) {
        Ok(repo) => repo,
        Err(error) => {
            log::warn!("git tree unavailable: {error}");
            return Ok(Json(serde_json::json!({
                "success": false,
                "error": error,
                "entries": [],
            })));
        }
    };
    let dir = validate_git_path(params.path.as_deref().unwrap_or(""), true).map_err(|error| {
        log::warn!("rejected tree path {:?}: {error}", params.path);
        StatusCode::BAD_REQUEST
    })?;
    ensure_git_path_contained(&repo, dir).map_err(|_| StatusCode::BAD_REQUEST)?;
    let mut entries: Vec<GitTreeEntry> = Vec::new();
    // `git ls-files` rejects an empty pathspec argument — omit it entirely
    // for the repo root instead of passing "".
    let mut ls_args: Vec<&str> = vec!["ls-files", "--cached", "--others", "--exclude-standard", "-z"];
    if !dir.is_empty() {
        ls_args.push(dir);
    }
    let listing = match run_git(&repo, &ls_args) {
        Ok(listing) => listing,
        Err(e) => {
            log::warn!("git ls-files failed for {repo}: {e}");
            return Ok(Json(serde_json::json!({
                "success": false,
                "error": format!("could not read repository tree: {e}"),
                "entries": [],
            })));
        }
    };
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let status_by_path = match porcelain::collect_status(&repo) {
        Ok(entries) => porcelain::status_letter_map(&entries),
        Err(e) => {
            log::warn!("git status failed for {repo}: {e}");
            return Ok(Json(serde_json::json!({
                "success": false,
                "error": format!("could not read repository status: {e}"),
                "entries": [],
            })));
        }
    };
    for path in listing.split('\0').filter(|p| !p.is_empty()) {
        let rel = path.trim().to_string();
        if rel.is_empty() {
            continue;
        }
        let rest = if dir
            .is_empty() { rel.clone() } else { {
                rel.strip_prefix(&format!("{dir}/")).unwrap_or(&rel).to_string()
            } };
        if rest.is_empty() {
            continue;
        }
        if let Some(idx) = rest.find('/') {
            // Direct child directory of the requested path.
            let dir_name = rest[..idx].to_string();
            let dir_path = if dir.is_empty() { dir_name.clone() } else { format!("{dir}/{dir_name}") };
            if seen.insert(format!("d:{dir_path}")) {
                entries.push(GitTreeEntry {
                    path: dir_path,
                    is_dir: true,
                    status: String::new(),
                });
            }
        } else {
            let full = if dir.is_empty() { rest.clone() } else { format!("{dir}/{rest}") };
            if seen.insert(format!("f:{full}")) {
                entries.push(GitTreeEntry {
                    status: status_by_path.get(&full).cloned().unwrap_or_else(String::new),
                    path: full,
                    is_dir: false,
                });
            }
        }
    }
    // Deleted files no longer appear in ls-files — surface them from status.
    for (path, letter) in &status_by_path {
        if letter == "D" {
            let in_scope = dir.is_empty() || path.starts_with(&format!("{dir}/"));
            if in_scope && seen.insert(format!("f:{path}")) {
                entries.push(GitTreeEntry {
                    path: path.clone(),
                    is_dir: false,
                    status: letter.clone(),
                });
            }
        }
    }
    entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then(a.path.cmp(&b.path)));
    Ok(Json(serde_json::json!({ "success": true, "entries": entries })))
}

/// #1506 — pull the current branch from origin (editor toolbar button);
/// fast-forward only so a confused checkout never loses local work silently.
pub async fn git_pull(
    State(_state): State<Arc<AppState>>,
    Query(params): Query<GitQuery>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let repo = match resolve_repo(params.repo.as_deref()) {
        Ok(repo) => repo,
        Err(error) => return Ok(failure_json("pull", error)),
    };
    match run_git(&repo, &["pull", "--ff-only", "origin"])
    {
        Ok(out) => Ok(Json(serde_json::json!({ "status": "success", "output": out.trim() }))),
        Err(e) => Ok(Json(serde_json::json!({ "status": "failure", "error": e }))),
    }
}
