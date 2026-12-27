use super::*;
use crate::git;

#[derive(Deserialize)]
pub struct GitDiffQuery {
    pub path: Option<String>,
    pub file: Option<String>,
}

#[derive(Deserialize)]
pub struct GitCommitRequest {
    pub message: Option<String>,
    #[serde(default)]
    pub files: Vec<String>,
}

const GIT_NO_REPO: &str = "editor-git-no-repo";
const GIT_FAILED: &str = "editor-git-failed";

pub async fn git_status(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let (root, _scope) = request_workspace(&state, &headers)?;
    if !git::is_repo(&root) {
        return Ok(Json(serde_json::json!({
            "success": false,
            "repo_available": false,
            "code": GIT_NO_REPO,
            "error": GIT_NO_REPO,
            "branch": null,
            "files": [],
            "clean": false,
        })));
    }
    match git::status(&root) {
        Ok(outcome) => Ok(Json(serde_json::json!({
            "success": true,
            "repo_available": true,
            "branch": outcome.branch,
            "files": outcome.files,
            "clean": outcome.files.is_empty(),
        }))),
        Err(error) => {
            log::warn!("boteditor git status failed: {error}");
            Ok(Json(serde_json::json!({
                "success": false,
                "repo_available": true,
                "code": GIT_FAILED,
                "error": GIT_FAILED,
                "branch": null,
                "files": [],
                "clean": false,
            })))
        }
    }
}

async fn git_diff_for(
    state: &Arc<AppState>,
    headers: &HeaderMap,
    raw_path: Option<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let (root, _scope) = request_workspace(state, headers)?;
    let raw = raw_path.unwrap_or_default();
    if raw.trim().is_empty() {
        return Err((StatusCode::BAD_REQUEST, "File path is required".to_string()));
    }
    let (relative, _full) = request_path(&root, &raw, "boteditor::git_diff")?;
    if !git::is_repo(&root) {
        return Ok(Json(serde_json::json!({
            "success": false,
            "code": GIT_NO_REPO,
            "error": GIT_NO_REPO,
            "file": relative,
            "diff": "",
            "state": "unavailable",
        })));
    }
    let outcome = git::diff(&root, &relative);
    let mut body = serde_json::json!({
        "success": outcome.state != "error",
        "file": outcome.file,
        "diff": outcome.diff,
        "state": outcome.state,
    });
    if let Some(error) = outcome.error {
        log::warn!("boteditor git diff failed for {}: {error}", outcome.file);
        body["code"] = serde_json::Value::String(GIT_FAILED.to_string());
        body["error"] = serde_json::Value::String(GIT_FAILED.to_string());
    }
    Ok(Json(body))
}

pub async fn git_diff_query(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(params): Query<GitDiffQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let raw = params.path.or(params.file);
    git_diff_for(&state, &headers, raw).await
}

pub async fn git_diff_path(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(path): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    git_diff_for(&state, &headers, Some(path)).await
}

pub async fn git_commit(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(payload): Json<GitCommitRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let (root, _scope) = request_workspace(&state, &headers)?;
    let message = payload.message.unwrap_or_default();
    if message.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Commit message is required".to_string(),
        ));
    }
    let mut files = Vec::with_capacity(payload.files.len());
    for raw in &payload.files {
        let (relative, _full) = request_path(&root, raw, "boteditor::git_commit")?;
        files.push(relative);
    }
    if !git::is_repo(&root) {
        return Ok(Json(serde_json::json!({
            "success": false,
            "status": "failure",
            "code": GIT_NO_REPO,
            "error": GIT_NO_REPO,
        })));
    }
    match git::commit(&root, &message, &files) {
        Ok(outcome) => Ok(Json(serde_json::json!({
            "success": true,
            "status": "success",
            "hash": outcome.hash,
            "output": outcome.output,
            "message": message.trim(),
            "files": files,
        }))),
        Err(error) => {
            let lower = error.to_ascii_lowercase();
            let code = if lower.contains("nothing to commit")
                || lower.contains("no changes added")
            {
                "editor-git-nothing-to-commit"
            } else {
                "editor-git-commit-failed"
            };
            log::warn!("boteditor git commit failed: {error}");
            Ok(Json(serde_json::json!({
                "success": false,
                "status": "failure",
                "code": code,
                "error": code,
            })))
        }
    }
}
