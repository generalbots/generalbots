use super::*;
use crate::fixtures;
use crate::storage;

#[derive(Deserialize)]
pub struct SearchQuery {
    pub q: Option<String>,
    pub path: Option<String>,
}

#[derive(Serialize)]
pub struct SearchResponse {
    pub success: bool,
    pub query: String,
    pub matches: Vec<workspace::SearchMatch>,
    pub truncated: bool,
}

#[derive(Serialize)]
pub struct WorkspaceInfo {
    pub sample: bool,
    pub name: Option<String>,
    pub org_id: Option<String>,
    pub branch_id: Option<String>,
}

#[derive(Serialize)]
pub struct WorkspaceFileInfo {
    pub path: String,
    pub drive_bucket: String,
    pub drive_path: String,
}

#[derive(Serialize)]
pub struct WorkspaceInfoResponse {
    pub success: bool,
    pub workspace: WorkspaceInfo,
    pub files: Vec<String>,
    pub entries: Vec<WorkspaceFileInfo>,
}

pub async fn workspace_info(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<WorkspaceInfoResponse>, (StatusCode, String)> {
    let (root, scope) = request_workspace(&state, &headers)?;
    let files = workspace::list_files(&root)
        .map_err(|error| sanitized_internal("boteditor::workspace_info", error))?;
    let entries: Vec<WorkspaceFileInfo> = files
        .iter()
        .map(|path| {
            let (drive_bucket, drive_path) = storage::mapping_or_default(
                &state.conn,
                scope.branch_id,
                &state.bucket_name,
                path,
            );
            WorkspaceFileInfo {
                path: path.clone(),
                drive_bucket,
                drive_path,
            }
        })
        .collect();
    let name = if scope.sample {
        Some(fixtures::SAMPLE_PROJECT_NAME.to_string())
    } else {
        None
    };
    Ok(Json(WorkspaceInfoResponse {
        success: true,
        workspace: WorkspaceInfo {
            sample: scope.sample,
            name,
            org_id: scope.org_id.map(|id| id.to_string()),
            branch_id: scope.branch_id.map(|id| id.to_string()),
        },
        files,
        entries,
    }))
}

pub async fn search_files(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(params): Query<SearchQuery>,
) -> Result<Json<SearchResponse>, (StatusCode, String)> {
    let (root, _scope) = request_workspace(&state, &headers)?;
    let query = params.q.unwrap_or_default().trim().to_string();
    if query.chars().count() > 200 {
        return Err((
            StatusCode::BAD_REQUEST,
            "Search query is too long".to_string(),
        ));
    }
    if query.is_empty() {
        return Ok(Json(SearchResponse {
            success: true,
            query,
            matches: Vec::new(),
            truncated: false,
        }));
    }
    let outcome = workspace::search_workspace(&root, &query, params.path.as_deref())
        .map_err(|error| sanitized_internal("boteditor::search_files", error))?;
    Ok(Json(SearchResponse {
        success: true,
        query,
        matches: outcome.matches,
        truncated: outcome.truncated,
    }))
}


/// Explicitly initialize a signed-in branch workspace that is still empty.
/// Existing tenant files are never overwritten; a non-empty workspace is
/// returned unchanged so shared data cannot be replaced or committed.
pub async fn init_workspace(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let (root, scope) = request_workspace(&state, &headers)?;
    let (Some(org_id), Some(branch_id)) = (scope.org_id, scope.branch_id) else {
        return Err((
            StatusCode::FORBIDDEN,
            "workspace_scope_required".to_string(),
        ));
    };
    let workspace_name = if scope.sample {
        Some(fixtures::SAMPLE_PROJECT_NAME.to_string())
    } else {
        None
    };
    let existing = workspace::list_files(&root)
        .map_err(|error| sanitized_internal("boteditor::init_workspace", error))?;
    if !existing.is_empty() {
        return Ok(Json(serde_json::json!({
            "success": true,
            "initialized": false,
            "reason": "workspace_not_empty",
            "workspace": {
                "sample": scope.sample,
                "name": workspace_name,
                "org_id": scope.org_id.map(|id| id.to_string()),
                "branch_id": scope.branch_id.map(|id| id.to_string()),
            },
            "files": existing,
        })));
    }
    fixtures::ensure_branch_fixture(&state.conn, org_id, branch_id, &root)
        .map_err(|error| sanitized_internal("boteditor::init_workspace", error))?;
    let files = workspace::list_files(&root)
        .map_err(|error| sanitized_internal("boteditor::init_workspace", error))?;
    let entries: Vec<serde_json::Value> = files
        .iter()
        .map(|path| {
            let (drive_bucket, drive_path) = storage::mapping_or_default(
                &state.conn,
                scope.branch_id,
                &state.bucket_name,
                path,
            );
            serde_json::json!({
                "path": path,
                "drive_bucket": drive_bucket,
                "drive_path": drive_path,
            })
        })
        .collect();
    Ok(Json(serde_json::json!({
        "success": true,
        "initialized": true,
        "workspace": {
            "sample": scope.sample,
            "name": workspace_name,
            "org_id": scope.org_id.map(|id| id.to_string()),
            "branch_id": scope.branch_id.map(|id| id.to_string()),
        },
        "files": files,
        "entries": entries,
    })))
}
