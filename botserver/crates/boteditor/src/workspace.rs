//! Tenant/branch-scoped Editor workspace, file tree and search helpers.

use axum::http::HeaderMap;
use botcore::shared::state::AppState;
use botsecurity_core::path_guard::{PathGuard, PathGuardConfig, PathGuardError};
use diesel::prelude::*;
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use uuid::Uuid;

use crate::fixtures;
use crate::storage;

const MAX_SEARCH_FILE_BYTES: u64 = 512 * 1024;
const MAX_SEARCH_MATCHES: usize = 200;

#[derive(Debug, Clone)]
pub struct WorkspaceScope {
    pub org_id: Option<Uuid>,
    pub branch_id: Option<Uuid>,
    pub sample: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchMatch {
    pub path: String,
    pub line: usize,
    pub column: usize,
    pub preview: String,
}

#[derive(Debug, Clone)]
pub struct SearchOutcome {
    pub matches: Vec<SearchMatch>,
    pub truncated: bool,
}

fn legacy_scope() -> WorkspaceScope {
    WorkspaceScope {
        org_id: None,
        branch_id: None,
        sample: false,
    }
}

/// Resolve the caller's verified branch. Unauthenticated/local requests keep
/// the historical legacy workspace instead of writing into a guessed tenant.
pub fn resolve_scope(state: &Arc<AppState>, headers: &HeaderMap) -> WorkspaceScope {
    let mut conn = match state.conn.get() {
        Ok(conn) => conn,
        Err(e) => {
            log::warn!("boteditor scope lookup skipped: {e}");
            return legacy_scope();
        }
    };
    let branch = botsecurity_core::scope::branch_from_jwt(headers, &mut conn)
        .filter(|id| !id.is_nil());
    let Some(branch_id) = branch else {
        return legacy_scope();
    };
    #[derive(diesel::QueryableByName)]
    struct OrgRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        org_id: Uuid,
    }
    let org_id = diesel::sql_query("SELECT org_id FROM branches WHERE id = $1 LIMIT 1")
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .get_result::<OrgRow>(&mut conn)
        .ok()
        .map(|row| row.org_id);
    WorkspaceScope {
        org_id,
        branch_id: Some(branch_id),
        sample: branch_id == fixtures::SAMPLE_BRANCH_ID,
    }
}

pub fn workspace_root(state: &Arc<AppState>, scope: &WorkspaceScope) -> PathBuf {
    if let Some(branch_id) = scope.branch_id {
        let org = scope
            .org_id
            .map(|id| id.to_string())
            .unwrap_or_else(|| "none".to_string());
        return PathBuf::from(botcore::shared::utils::get_stack_path())
            .join("data")
            .join("editor-workspaces")
            .join(org)
            .join(branch_id.to_string());
    }
    if !state.bucket_name.is_empty() {
        return std::env::temp_dir()
            .join("gb-editor")
            .join(&state.bucket_name);
    }
    match std::env::var("EDITOR_WORKSPACE") {
        Ok(value) if !value.trim().is_empty() => PathBuf::from(value),
        _ => std::env::temp_dir().join("gb-editor").join("default"),
    }
}

/// Prepare the workspace directory and seed the deterministic sample project
/// for the dedicated sample branch. Other branches keep an honest empty tree.
pub fn prepare_workspace(
    state: &Arc<AppState>,
    headers: &HeaderMap,
) -> Result<(PathBuf, WorkspaceScope), String> {
    let scope = resolve_scope(state, headers);
    let root = workspace_root(state, &scope);
    std::fs::create_dir_all(&root)
        .map_err(|e| format!("create editor workspace {}: {e}", root.display()))?;
    if scope.branch_id.is_some() {
        if let Err(e) = storage::ensure_schema_for_pool(&state.conn) {
            log::warn!("boteditor schema setup failed: {}", e.1);
        }
        if scope.sample {
            let org = scope.org_id.unwrap_or(fixtures::SAMPLE_ORG_ID);
            if let Some(branch) = scope.branch_id {
                if let Err(e) =
                    fixtures::ensure_sample_fixture(&state.conn, org, branch, &root)
                {
                    log::error!("boteditor sample fixture failed: {e}");
                }
            }
        }
    }
    Ok((root, scope))
}

pub fn editor_path_guard() -> PathGuard {
    PathGuard::new(
        PathGuardConfig::new()
            .allow_hidden(true)
            .with_denied_extensions(Vec::new())
            .with_max_depth(64),
    )
}

pub fn is_internal_path(path: &str) -> bool {
    path.split(['/', '\\'])
        .any(|segment| segment.eq_ignore_ascii_case(".git"))
}

pub fn resolve_under_root(
    root: &Path,
    path: &str,
) -> Result<PathBuf, PathGuardError> {
    let full = editor_path_guard().validate_relative_under(root, Path::new(path))?;
    let relative = match full.strip_prefix(root) {
        Ok(relative) => relative,
        Err(_) => return Err(PathGuardError::OutsideAllowedRoot),
    };
    let relative = relative.to_string_lossy().replace('\\', "/");
    if relative.is_empty() {
        return Err(PathGuardError::EmptyPath);
    }
    if is_internal_path(&relative) {
        return Err(PathGuardError::InvalidComponent);
    }
    Ok(full)
}

/// Validate a client path and return both its normalized relative form and
/// absolute path under the workspace root.
pub fn validate_relative(
    root: &Path,
    path: &str,
) -> Result<(String, PathBuf), PathGuardError> {
    let full = resolve_under_root(root, path)?;
    let relative = match full.strip_prefix(root) {
        Ok(relative) => relative,
        Err(_) => return Err(PathGuardError::OutsideAllowedRoot),
    };
    let relative = relative.to_string_lossy().replace('\\', "/");
    Ok((relative, full))
}

fn skipped_dir(name: &str) -> bool {
    matches!(
        name,
        ".git" | "node_modules" | "target" | ".cache" | ".next" | "dist"
    )
}

/// Recursively list workspace files as sorted `/`-separated relative paths.
pub fn list_files(root: &Path) -> Result<Vec<String>, String> {
    let mut files = BTreeSet::new();
    if !root.exists() {
        return Ok(Vec::new());
    }
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(format!("read {}: {e}", dir.display())),
        };
        for entry in entries {
            let entry = entry.map_err(|e| format!("read entry in {}: {e}", dir.display()))?;
            let name = entry.file_name().to_string_lossy().to_string();
            if skipped_dir(&name) {
                continue;
            }
            let file_type = match entry.file_type() {
                Ok(file_type) => file_type,
                Err(e) => {
                    log::warn!("boteditor skip unreadable entry {name}: {e}");
                    continue;
                }
            };
            if file_type.is_symlink() {
                continue;
            }
            let path = entry.path();
            if file_type.is_dir() {
                stack.push(path);
            } else if file_type.is_file() {
                if let Ok(relative) = path.strip_prefix(root) {
                    files.insert(relative.to_string_lossy().replace('\\', "/"));
                }
            }
        }
    }
    Ok(files.into_iter().collect())
}

/// Deterministic short revision identifier for optimistic save checks.
pub fn content_revision(content: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in content.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Case-insensitive literal search over workspace files. Hidden/internal
/// directories are skipped and results are deterministic.
pub fn search_workspace(
    root: &Path,
    query: &str,
    path_filter: Option<&str>,
) -> Result<SearchOutcome, String> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Ok(SearchOutcome {
            matches: Vec::new(),
            truncated: false,
        });
    }
    let prefix = match path_filter.map(str::trim).filter(|p| !p.is_empty()) {
        Some(raw) => {
            let (relative, _full) = validate_relative(root, raw)
                .map_err(|e| format!("invalid search path: {e:?}"))?;
            Some(relative)
        }
        None => None,
    };
    let files = list_files(root)?;
    let mut matches = Vec::new();
    let mut truncated = false;
    'files: for relative in files {
        if let Some(prefix) = prefix.as_deref() {
            if relative != prefix && !relative.starts_with(&format!("{prefix}/")) {
                continue;
            }
        }
        let full = root.join(&relative);
        let metadata = match std::fs::metadata(&full) {
            Ok(metadata) => metadata,
            Err(e) => {
                log::warn!("boteditor search skip {relative}: {e}");
                continue;
            }
        };
        if metadata.len() > MAX_SEARCH_FILE_BYTES {
            continue;
        }
        let bytes = match std::fs::read(&full) {
            Ok(bytes) => bytes,
            Err(e) => {
                log::warn!("boteditor search read {relative}: {e}");
                continue;
            }
        };
        if bytes.contains(&0) {
            continue;
        }
        let text = match String::from_utf8(bytes) {
            Ok(text) => text,
            Err(_) => continue,
        };
        for (index, line) in text.lines().enumerate() {
            let lower = line.to_lowercase();
            if let Some(byte_index) = lower.find(&needle) {
                let mut column = 1;
                for (byte, _) in line.char_indices() {
                    if byte >= byte_index {
                        break;
                    }
                    column += 1;
                }
                let preview: String = line.trim().chars().take(200).collect();
                matches.push(SearchMatch {
                    path: relative.clone(),
                    line: index + 1,
                    column,
                    preview,
                });
                if matches.len() >= MAX_SEARCH_MATCHES {
                    truncated = true;
                    break 'files;
                }
            }
        }
    }
    Ok(SearchOutcome { matches, truncated })
}
