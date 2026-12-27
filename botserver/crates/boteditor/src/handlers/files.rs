use super::*;
use crate::storage;
use crate::workspace::content_revision;

pub async fn list_files(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<FileListResponse>, (StatusCode, String)> {
    let (root, _scope) = request_workspace(&state, &headers)?;
    let files = workspace::list_files(&root).map_err(|error| {
        sanitized_internal("boteditor::list_files", error)
    })?;
    Ok(Json(FileListResponse { files }))
}

pub async fn read_file(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(path): Path<String>,
) -> Result<Json<FileContentResponse>, (StatusCode, String)> {
    let (root, scope) = request_workspace(&state, &headers)?;
    let (relative, full) = request_path(&root, &path, "boteditor::read_file")?;
    match fs::read_to_string(&full).await {
        Ok(content) => {
            let revision = content_revision(&content);
            let (drive_bucket, drive_path) = storage::mapping_or_default(
                &state.conn,
                scope.branch_id,
                &state.bucket_name,
                &relative,
            );
            Ok(Json(FileContentResponse {
                success: true,
                path: relative,
                content,
                revision,
                drive_bucket,
                drive_path,
            }))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Err((StatusCode::NOT_FOUND, "File not found".to_string()))
        }
        Err(e) => {
            log::warn!("boteditor::read_file: failed to read {path:?}: {e}");
            Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                log_and_sanitize(&e, "boteditor::read_file", None).message,
            ))
        }
    }
}

pub async fn save_file(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(path): Path<String>,
    Json(payload): Json<SaveFileRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let (root, scope) = request_workspace(&state, &headers)?;
    let (relative, full) = request_path(&root, &path, "boteditor::save_file")?;
    let content = payload.content.unwrap_or_default();
    if let Some(expected) = payload
        .expected_revision
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        if let Ok(existing) = fs::read_to_string(&full).await {
            if content_revision(&existing) != expected {
                return Err((StatusCode::CONFLICT, "Version conflict".to_string()));
            }
        }
    }
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).await.map_err(|e| {
            log::warn!("boteditor::save_file: create parent failed for {relative}: {e}");
            sanitized_internal("boteditor::save_file", e)
        })?;
    }
    fs::write(&full, &content).await.map_err(|e| {
        log::error!("Editor write error: {e}");
        (StatusCode::INTERNAL_SERVER_ERROR, "Write error".to_string())
    })?;
    let revision = content_revision(&content);
    let (drive_bucket, drive_path) = storage::mapping_or_default(
        &state.conn,
        scope.branch_id,
        &state.bucket_name,
        &relative,
    );
    if let Err(error) = storage::upsert_file_record(
        &state.conn,
        scope.org_id,
        scope.branch_id,
        &relative,
        &content,
        &drive_bucket,
        &drive_path,
        &revision,
    ) {
        log::warn!("boteditor::save_file: mapping update failed for {relative}: {error}");
    }

    let key = full.to_string_lossy().to_string();
    let registry = editor_registry();
    let mut map = registry.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(session) = map.get_mut(&key) {
        session.undo_stack.push(content.clone());
        session.redo_stack.clear();
    } else {
        map.insert(
            key,
            EditorSession {
                undo_stack: vec![content.clone()],
                redo_stack: Vec::new(),
            },
        );
    }

    Ok(Json(serde_json::json!({
        "success": true,
        "status": "success",
        "path": relative,
        "bytes": content.len(),
        "revision": revision,
        "drive_bucket": drive_bucket,
        "drive_path": drive_path,
    })))
}

pub async fn handle_save_as() -> impl IntoResponse {
    Html(
        r##"<div class="save-dialog">
        <h3 data-i18n="editor-save-as-title">Save As</h3>
        <p class="hint" data-i18n="editor-save-as-hint">Enter a file path relative to your workspace.</p>
        <form hx-post="/api/editor/save" hx-target="#save-dialog" hx-swap="innerHTML">
            <input type="text" name="path" data-i18n-placeholder="editor-save-as-path-placeholder" placeholder="src/script.bas" />
            <textarea name="content" data-i18n-placeholder="editor-save-as-content-placeholder" placeholder="Paste file content here..." rows="6"></textarea>
            <button class="btn btn-primary btn-small" type="submit" data-i18n="editor-save">Save</button>
        </form>
        </div>"##,
    )
}

pub async fn save_file_alt(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<EditorQuery>,
    Form(payload): Form<FormContent>,
) -> Result<Html<String>, (StatusCode, String)> {
    let (root, scope) = request_workspace(&state, &headers)?;
    let path = query
        .path
        .or(payload.path)
        .unwrap_or_else(|| "untitled.txt".to_string());
    let (relative, full) = request_path(&root, &path, "boteditor::save_file_alt")?;
    let content = payload.content.unwrap_or_default();
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).await.map_err(|e| {
            sanitized_internal("boteditor::save_file_alt", e)
        })?;
    }
    match fs::write(&full, &content).await {
        Ok(()) => {
            let revision = content_revision(&content);
            let (drive_bucket, drive_path) = storage::mapping_or_default(
                &state.conn,
                scope.branch_id,
                &state.bucket_name,
                &relative,
            );
            if let Err(error) = storage::upsert_file_record(
                &state.conn,
                scope.org_id,
                scope.branch_id,
                &relative,
                &content,
                &drive_bucket,
                &drive_path,
                &revision,
            ) {
                log::warn!("boteditor::save_file_alt: mapping update failed: {error}");
            }
            let key = full.to_string_lossy().to_string();
            let registry = editor_registry();
            let mut map = registry.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(session) = map.get_mut(&key) {
                session.undo_stack.push(content);
                session.redo_stack.clear();
            } else {
                map.insert(
                    key,
                    EditorSession {
                        undo_stack: vec![content],
                        redo_stack: Vec::new(),
                    },
                );
            }
            Ok(Html(
                "<span class=\"save-notification ok\" data-i18n=\"editor-save-status-saved\">Saved</span>"
                    .to_string(),
            ))
        }
        Err(e) => {
            log::error!("Editor save error: {e}");
            Ok(Html(
                "<span class=\"save-notification error\" data-i18n=\"editor-save-status-failed\">Save failed</span>"
                    .to_string(),
            ))
        }
    }
}
