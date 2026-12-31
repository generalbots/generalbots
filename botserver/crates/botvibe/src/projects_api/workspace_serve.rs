//! `projects_api::workspace_serve` — split per #1443 (AGENTS.md 450-line rule).

use super::*;
use botsecurity_core::request_id::RequestId;

// The Properties dialog keeps a bounded history list for performance. Its
// rolled-up token totals and run count are computed by a separate project-wide
// aggregate below, so they never shrink when older runs fall past this limit.
const PROJECT_HISTORY_RUNS_SQL: &str = "\
SELECT r.run_id, r.state, r.intent, \
        r.config->>'pipeline_mode' AS pipeline_mode, \
        r.created_at, r.completed_at, r.error, \
        COALESCE(SUM(t.tokens_used), 0)::bigint AS tokens_total, \
        COALESCE(SUM((t.metadata->>'input_tokens')::bigint), 0)::bigint AS tokens_input, \
        COALESCE(SUM((t.metadata->>'output_tokens')::bigint), 0)::bigint AS tokens_output \
 FROM vibe_runs r \
 LEFT JOIN vibe_telemetry t ON t.run_id = r.run_id \
 WHERE r.config->>'project_id' = $1 \
 GROUP BY r.run_id \
 ORDER BY r.created_at DESC, r.run_id DESC \
 LIMIT 200";

const PROJECT_HISTORY_TOTALS_SQL: &str = "\
SELECT COUNT(*)::bigint AS run_count, \
       COALESCE(SUM(per_run.tokens_total), 0)::bigint AS tokens_total, \
       COALESCE(SUM(per_run.tokens_input), 0)::bigint AS tokens_input, \
       COALESCE(SUM(per_run.tokens_output), 0)::bigint AS tokens_output \
 FROM ( \
     SELECT r.run_id, \
            GREATEST(COALESCE(SUM(t.tokens_used), 0), 0)::bigint AS tokens_total, \
            GREATEST(COALESCE(SUM((t.metadata->>'input_tokens')::bigint), 0), 0)::bigint AS tokens_input, \
            GREATEST(COALESCE(SUM((t.metadata->>'output_tokens')::bigint), 0), 0)::bigint AS tokens_output \
     FROM vibe_runs r \
     LEFT JOIN vibe_telemetry t ON t.run_id = r.run_id \
     WHERE r.config->>'project_id' = $1 \
     GROUP BY r.run_id \
 ) per_run";

pub(crate) async fn serve_project_file(
    Extension(registry): Extension<ProjectRegistryRef>,
    Extension(rbac): Extension<ProjectRbac>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((id, path)): Path<(Uuid, String)>,
    Query(query): Query<ServeQuery>,
) -> Response {
    // #1340 — an anonymous request here is the embedded-iframe transport
    // (no Authorization header possible): re-authenticate via `?token=`.
    let user = if user.is_authenticated() {
        user
    } else {
        match resolve_iframe_user(query.token.clone()) {
            Some(u) => u,
            None => return (StatusCode::UNAUTHORIZED, "unauthorized").into_response(),
        }
    };
    if let Err(e) = rbac.require_role(user.user_id, id, ProjectRole::Viewer) {
        log::warn!("Vibe serve forbidden: {e}");
        return (StatusCode::FORBIDDEN, "forbidden").into_response();
    }
    let project = match registry.get(id) {
        Ok(Some(p)) => p,
        Ok(None) => return (StatusCode::NOT_FOUND, "project not found").into_response(),
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    };
    let key = workspace_key(&project);
    let mut rel = path.trim().to_string();
    if rel.is_empty() || rel.ends_with('/') {
        rel.push_str("index.html");
    }
    let bytes = match harness::read_rel_file(&key, &rel, 16 * 1024 * 1024) {
        Ok(b) => b,
        Err(e) => {
            log::warn!("Vibe serve {key}/{rel}: {e}");
            return (StatusCode::NOT_FOUND, "app file not found").into_response();
        }
    };
    let mime = serve_mime_for(&rel);
    let body: axum::body::Body = if mime.starts_with("text/html") {
        match (std::str::from_utf8(&bytes), query.token.as_deref()) {
            (Ok(text), Some(token)) => serve_inject_token(text, token).into_bytes().into(),
            _ => bytes.into(),
        }
    } else {
        bytes.into()
    };
    let mut response = (
        StatusCode::OK,
        [
            (axum::http::header::CONTENT_TYPE, mime),
            (axum::http::header::CACHE_CONTROL, "no-store"),
        ],
        body,
    )
        .into_response();
    // An explicit static Website preview is confined to the Suite and has
    // an opaque origin. Never embed a token-bearing document.
    if query.preview.as_deref() == Some("static")
        && query.token.is_none()
        && project.project_type == "website"
        && rel == "index.html"
    {
        use axum::http::{header, HeaderValue};
        let headers = response.headers_mut();
        headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("SAMEORIGIN"));
        headers.insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("frame-ancestors 'self'; sandbox allow-scripts; form-action 'none'"),
        );
    }
    response
}

pub(crate) async fn write_project_file(
    Extension(registry): Extension<ProjectRegistryRef>,
    Extension(rbac): Extension<ProjectRbac>,
    Extension(user): Extension<AuthenticatedUser>,
    Extension(request_id): Extension<RequestId>,
    Path(id): Path<Uuid>,
    Json(req): Json<WriteWorkspaceFileRequest>,
) -> (StatusCode, Json<WorkspaceFilesResponse>) {
    let rid = request_id.id.as_str();
    if let Err(e) = rbac.require_role(user.user_id, id, ProjectRole::Developer) {
        return ws_forbidden(e);
    }
    if req.path.trim().is_empty() {
        return ws_error(
            StatusCode::BAD_REQUEST,
            "invalid_path",
            Some(id),
            None,
            "path must not be empty".to_string(),
            Some(rid),
        );
    }
    let project = match registry.get(id) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return ws_error(
                StatusCode::NOT_FOUND,
                "project_not_found",
                Some(id),
                None,
                format!("project {id} not found"),
                Some(rid),
            )
        }
        Err(e) => {
            return ws_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "workspace_unavailable",
                Some(id),
                None,
                e,
                Some(rid),
            )
        }
    };
    let key = workspace_key(&project);
    // The editor persistence path is the host workspace itself. It is
    // deliberately independent of the project VM/runtime: an authorized editor
    // can still save README/source when provisioning or the app failed to start.
    let expected_revision = req.expected_revision.as_deref();
    match harness::write_rel_file_checked(&key, &req.path, req.content.as_bytes(), expected_revision) {
        Ok(harness::WriteRelFileOutcome::Written { revision }) => {
            log::info!(
                "Vibe workspace file written request_id={rid} project_id={id} path={:?} bytes={}",
                req.path, req.content.len()
            );
            let mut resp = ws_ok(id, key);
            resp.path = Some(req.path.clone());
            resp.bytes = Some(req.content.len());
            resp.revision = Some(revision);
            resp.request_id = Some(request_id.id.clone());
            (StatusCode::OK, Json(resp))
        }
        Ok(harness::WriteRelFileOutcome::Conflict { revision, content }) => {
            log::warn!(
                "Vibe workspace write conflict: file revision changed request_id={rid} project_id={id} path={:?}",
                req.path
            );
            (
                StatusCode::CONFLICT,
                Json(WorkspaceFilesResponse {
                    success: false,
                    project_id: Some(id),
                    workspace: Some(key),
                    files: None,
                    path: Some(req.path.clone()),
                    content: Some(String::from_utf8_lossy(&content).into_owned()),
                    bytes: Some(content.len()),
                    revision: Some(revision),
                    error: Some("file changed on disk; write rejected".to_string()),
                    code: Some("revision_conflict".to_string()),
                    request_id: Some(request_id.id.clone()),
                }),
            )
        }
        Err(e) => {
            let (status, code) = classify_workspace_error(&e);
            ws_error(status, code, Some(id), Some(key), e, Some(rid))
        }
    }
}

pub(crate) async fn project_run_history(
    Extension(registry): Extension<ProjectRegistryRef>,
    Extension(rbac): Extension<ProjectRbac>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<Uuid>,
) -> Response {
    let conn = match registry.conn() {
        Ok(c) => c,
        Err(e) => return history_resp(None, e),
    };
    if let Err(e) = rbac.require_role(user.user_id, id, ProjectRole::Viewer) {
        return (
            StatusCode::FORBIDDEN,
            Json(ProjectHistoryResponse {
                success: false,
                runs: Vec::new(),
                totals: ProjectTokenTotals {
                    tokens: 0,
                    input_tokens: 0,
                    output_tokens: 0,
                },
                run_count: 0,
                error: Some(e),
            }),
        )
            .into_response();
    }
    let want = id.to_string();
    let mut conn = conn;
    // Runs whose payload carries this project id, newest first with a stable
    // tie-breaker, with per-run token usage aggregated from telemetry rows.
    let runs = diesel::sql_query(PROJECT_HISTORY_RUNS_SQL)
        .bind::<diesel::sql_types::Text, _>(&want)
        .load::<HistoryRunRow>(&mut conn);
    let rows = match runs {
        Ok(rows) => rows,
        Err(e) => return history_resp(None, format!("run history: {e}")),
    };
    // Totals cover the full project, independent of the bounded detail list.
    // The inner GROUP BY emits one row per run (including zero-event runs via
    // the LEFT JOIN), so multiple telemetry rows aggregate exactly once and
    // the outer COUNT(*) is the true run count.
    let totals_row = diesel::sql_query(PROJECT_HISTORY_TOTALS_SQL)
        .bind::<diesel::sql_types::Text, _>(&want)
        .get_result::<HistoryTotalsRow>(&mut conn);
    let totals_row = match totals_row {
        Ok(row) => row,
        Err(e) => return history_resp(None, format!("run totals: {e}")),
    };
    let totals = ProjectTokenTotals {
        tokens: totals_row.tokens_total.max(0) as u64,
        input_tokens: totals_row.tokens_input.max(0) as u64,
        output_tokens: totals_row.tokens_output.max(0) as u64,
    };
    let out: Vec<ProjectRunRow> = rows
        .into_iter()
        .map(|r| ProjectRunRow {
            run_id: r.run_id,
            state: r.state,
            intent: r.intent,
            pipeline_mode: r.pipeline_mode,
            created_at: r.created_at.to_rfc3339(),
            completed_at: r.completed_at.map(|c| c.to_rfc3339()),
            error: r.error,
            tokens: ProjectTokenTotals {
                tokens: r.tokens_total.max(0) as u64,
                input_tokens: r.tokens_input.max(0) as u64,
                output_tokens: r.tokens_output.max(0) as u64,
            },
        })
        .collect();
    let run_count = totals_row.run_count.max(0) as u64;
    Json(ProjectHistoryResponse {
        success: true,
        runs: out,
        totals,
        run_count,
        error: None,
    })
    .into_response()
}
