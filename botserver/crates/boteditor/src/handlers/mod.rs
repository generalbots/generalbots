use axum::{
    body::Bytes,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse, Json},
    Form,
};
use botcore::shared::state::AppState;
use botsecurity_core::error_sanitizer::log_and_sanitize;
use botsecurity_core::path_guard::{PathGuardError};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use tokio::fs;

mod edits;
mod files;
mod git;
mod magic;
mod search;

use crate::workspace::{self, WorkspaceScope};

#[derive(Serialize)]
pub struct FileListResponse {
    pub files: Vec<String>,
}

#[derive(Serialize)]
pub struct FileContentResponse {
    pub success: bool,
    pub path: String,
    pub content: String,
    pub revision: String,
    pub drive_bucket: String,
    pub drive_path: String,
}

#[derive(Deserialize)]
pub struct SaveFileRequest {
    pub content: Option<String>,
    pub name: Option<String>,
    pub expected_revision: Option<String>,
}

#[derive(Deserialize)]
pub struct FormContent {
    pub content: Option<String>,
    pub path: Option<String>,
}

#[derive(Deserialize)]
pub struct MagicRequest {
    pub code: Option<String>,
}

#[derive(Serialize)]
pub struct MagicResponse {
    pub improved_code: Option<String>,
    pub explanation: Option<String>,
    pub suggestions: Option<Vec<MagicSuggestion>>,
}

#[derive(Serialize)]
pub struct MagicSuggestion {
    pub title: String,
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description_key: Option<String>,
}

#[derive(Deserialize)]
pub struct EditorQuery {
    pub path: Option<String>,
}

pub struct EditorSession {
    pub undo_stack: Vec<String>,
    pub redo_stack: Vec<String>,
}

pub type EditorRegistry = Arc<Mutex<HashMap<String, EditorSession>>>;

static REGISTRY: OnceLock<EditorRegistry> = OnceLock::new();

pub fn editor_registry() -> EditorRegistry {
    REGISTRY
        .get_or_init(|| Arc::new(Mutex::new(HashMap::new())))
        .clone()
}

pub(super) fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub(crate) fn resolve_under_root(
    root: &std::path::Path,
    path: &str,
) -> Result<std::path::PathBuf, PathGuardError> {
    workspace::resolve_under_root(root, path)
}

pub(crate) fn reject_path(
    context: &str,
    path: &str,
    error: &PathGuardError,
) -> (StatusCode, String) {
    log::warn!("{context}: rejected path {path:?}: {error}");
    (
        StatusCode::BAD_REQUEST,
        log_and_sanitize(error, context, None).message,
    )
}

pub(crate) fn sanitized_internal(
    context: &str,
    error: impl std::fmt::Display,
) -> (StatusCode, String) {
    let detail = error.to_string();
    log::error!("{context}: {detail}");
    let wrapped = std::io::Error::other(detail);
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        log_and_sanitize(&wrapped, context, None).message,
    )
}

pub(crate) fn request_workspace(
    state: &Arc<AppState>,
    headers: &HeaderMap,
) -> Result<(PathBuf, WorkspaceScope), (StatusCode, String)> {
    workspace::prepare_workspace(state, headers)
        .map_err(|error| sanitized_internal("boteditor::workspace", error))
}

pub(crate) fn request_path(
    root: &std::path::Path,
    raw: &str,
    context: &str,
) -> Result<(String, PathBuf), (StatusCode, String)> {
    workspace::validate_relative(root, raw)
        .map_err(|error| reject_path(context, raw, &error))
}

/// Read the request body as JSON or url-encoded form, matching either API
/// clients or HTMX form submissions.
pub(crate) fn decode_form_or_json<T>(
    headers: &HeaderMap,
    body: &Bytes,
    context: &str,
) -> Result<T, (StatusCode, String)>
where
    T: serde::de::DeserializeOwned,
{
    let is_json = headers
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.to_ascii_lowercase().contains("json"));
    if is_json {
        serde_json::from_slice::<T>(body).map_err(|error| {
            log::warn!("{context}: invalid JSON body: {error}");
            (StatusCode::BAD_REQUEST, "Invalid request body".to_string())
        })
    } else {
        serde_urlencoded::from_bytes::<T>(body).map_err(|error| {
            log::warn!("{context}: invalid form body: {error}");
            (StatusCode::BAD_REQUEST, "Invalid request body".to_string())
        })
    }
}

pub(crate) fn is_json_request(headers: &HeaderMap) -> bool {
    headers
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.to_ascii_lowercase().contains("json"))
}

pub use edits::{handle_format, handle_redo, handle_undo};
pub use files::{handle_save_as, list_files, read_file, save_file, save_file_alt};
pub use git::{git_commit, git_diff_path, git_diff_query, git_status};
pub use magic::handle_magic;
pub use search::{init_workspace, search_files, workspace_info};

#[cfg(test)]
mod path_guard_tests {
    use super::resolve_under_root;
    use std::path::Path;

    const ROOT: &str = "/tmp/gb-editor/test-root";

    #[test]
    fn hostile_editor_paths_are_rejected() {
        let root = Path::new(ROOT);
        for hostile in [
            "../secret.bas",
            "a/../../secret",
            "/etc/passwd",
            "/tmp/gb-editor/other/file.bas",
            "file\0.bas",
            "a\\b.bas",
            "file;rm.bas",
            ".",
            ".git/config",
            ".git/hooks/pre-commit",
        ] {
            assert!(
                resolve_under_root(root, hostile).is_err(),
                "{hostile:?} must be rejected"
            );
        }
    }

    #[test]
    fn over_depth_editor_paths_are_rejected() {
        let root = Path::new(ROOT);
        assert!(resolve_under_root(root, &vec!["a"; 70].join("/")).is_err());
    }

    #[test]
    fn valid_editor_paths_resolve_under_the_workspace() {
        let root = Path::new(ROOT);
        assert_eq!(
            resolve_under_root(root, "src/script.bas").ok(),
            Some(root.join("src/script.bas"))
        );
        assert_eq!(
            resolve_under_root(root, "./.gbdialog/start.bas").ok(),
            Some(root.join(".gbdialog/start.bas"))
        );
    }

    #[cfg(unix)]
    #[test]
    fn symlink_escape_is_rejected() {
        let root = std::env::temp_dir().join(format!("boteditor-pg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("create temp root");
        std::os::unix::fs::symlink("/etc", root.join("escape")).expect("create symlink");
        assert!(resolve_under_root(&root, "escape/passwd").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
