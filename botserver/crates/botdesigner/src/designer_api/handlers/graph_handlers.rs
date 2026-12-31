//! JSON graph, validation, export, deploy, history and fixture handlers (#4737).

use std::sync::Arc;

use axum::{
    extract::{Extension, Query, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use serde::Deserialize;
use serde::Serialize;
use serde_json::{json, Value};

use super::super::fixture;
use super::super::graph::{prepare_graph, safe_bas_file_name};
use super::super::store;
use crate::DesignerState;
use botsecurity_auth::auth_api::types::AuthenticatedUser;

#[derive(Debug, Deserialize)]
pub struct HistoryRestoreRequest {
    pub change_id: String,
    #[serde(default)]
    pub dialog_id: Option<String>,
}

fn status_for(code: &str) -> StatusCode {
    match code {
        "unauthorized" => StatusCode::UNAUTHORIZED,
        "scope_required" => StatusCode::FORBIDDEN,
        "invalid_id"
        | "invalid_nodes"
        | "invalid_connections"
        | "invalid_graph"
        | "invalid_change_id"
        | "missing_target"
        | "validation_failed"
        | "invalid_path" => StatusCode::BAD_REQUEST,
        "forbidden" | "fixture_forbidden" => StatusCode::FORBIDDEN,
        "not_found" => StatusCode::NOT_FOUND,
        "drive_unavailable" => StatusCode::BAD_GATEWAY,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

pub fn store_error(failure: super::super::store::StoreFailure) -> (StatusCode, Json<Value>) {
    if let Some(detail) = failure.detail.as_deref() {
        log::error!("Designer API {}: {}", failure.code, detail);
    }
    let status = status_for(failure.code);
    let mut body = json!({ "ok": false, "error_code": failure.code });
    if let Some(validation) = failure.validation {
        if let Ok(encoded) = serde_json::to_value(&validation) {
            if let Some(object) = body.as_object_mut() {
                object.insert("validation".to_string(), encoded);
            }
        }
    }
    (status, Json(body))
}

fn with_ok<T: Serialize>(value: &T) -> Result<Json<Value>, ()> {
    let mut encoded = serde_json::to_value(value).map_err(|_| ())?;
    if let Some(object) = encoded.as_object_mut() {
        object.insert("ok".to_string(), Value::Bool(true));
    }
    Ok(Json(encoded))
}

fn db_failure(error: impl ToString) -> super::super::store::StoreFailure {
    super::super::store::StoreFailure::new("database_error", error.to_string())
}

pub fn files_json(
    state: &DesignerState,
    conn: &mut diesel::PgConnection,
    scope: &store::DesignerScope,
) -> Result<Value, super::super::store::StoreFailure> {
    let dialogs = store::list_dialogs(state, conn, scope)?;
    let scripts = store::list_scripts(state, conn, scope)?;
    let templates = fixture::template_summaries();
    Ok(json!({
        "templates": templates,
        "dialogs": dialogs,
        "scripts": scripts,
    }))
}

pub async fn handle_load_graph(
    State(state): State<Arc<DesignerState>>,
    headers: HeaderMap,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<super::super::types::FileQuery>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let state_for_task = state.clone();
    let joined = tokio::task::spawn_blocking(move || {
        let mut conn = state_for_task
            .conn
            .get()
            .map_err(|error| db_failure(error))?;
        let scope = store::resolve_scope(&state_for_task, &mut conn, &headers, &user)?;
        store::load_graph(
            &state_for_task,
            &mut conn,
            params.id.as_deref(),
            params.path.as_deref(),
            params.template.as_deref(),
            None,
            &scope,
        )
    })
    .await;
    match joined {
        Ok(Ok(loaded)) => with_ok(&loaded).map_err(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "ok": false, "error_code": "serialization_error" })),
            )
        }),
        Ok(Err(failure)) => Err(store_error(failure)),
        Err(error) => Err(store_error(db_failure(error))),
    }
}

pub async fn handle_save_graph(
    State(state): State<Arc<DesignerState>>,
    headers: HeaderMap,
    Extension(user): Extension<AuthenticatedUser>,
    Json(payload): Json<super::super::types::SaveRequest>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let state_for_task = state.clone();
    let joined = tokio::task::spawn_blocking(move || {
        let mut conn = state_for_task
            .conn
            .get()
            .map_err(|error| db_failure(error))?;
        let scope = store::resolve_scope(&state_for_task, &mut conn, &headers, &user)?;
        store::save_document(&state_for_task, &mut conn, &payload, None, false, &scope)
    })
    .await;
    match joined {
        Ok(Ok(outcome)) => with_ok(&outcome).map_err(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "ok": false, "error_code": "serialization_error" })),
            )
        }),
        Ok(Err(failure)) => Err(store_error(failure)),
        Err(error) => Err(store_error(db_failure(error))),
    }
}

pub async fn handle_deploy(
    State(state): State<Arc<DesignerState>>,
    headers: HeaderMap,
    Extension(user): Extension<AuthenticatedUser>,
    Json(payload): Json<super::super::types::SaveRequest>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let state_for_task = state.clone();
    let joined = tokio::task::spawn_blocking(move || {
        let mut conn = state_for_task
            .conn
            .get()
            .map_err(|error| db_failure(error))?;
        let scope = store::resolve_scope(&state_for_task, &mut conn, &headers, &user)?;
        store::deploy_document(&state_for_task, &mut conn, &payload, &scope)
    })
    .await;
    match joined {
        Ok(Ok(outcome)) => with_ok(&outcome).map_err(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "ok": false, "error_code": "serialization_error" })),
            )
        }),
        Ok(Err(failure)) => Err(store_error(failure)),
        Err(error) => Err(store_error(db_failure(error))),
    }
}

pub async fn handle_export_graph(
    State(_state): State<Arc<DesignerState>>,
    Json(payload): Json<super::super::types::SaveRequest>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let prepared = prepare_graph(
        payload.name.as_deref(),
        payload.content.as_deref(),
        payload.nodes.as_ref(),
        payload.connections.as_ref(),
        None,
    )
    .map_err(|_| {
        (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error_code": "invalid_graph" })),
        )
    })?;
    let filename = safe_bas_file_name(payload.name.as_deref().unwrap_or("dialog"));
    Ok(Json(json!({
        "ok": true,
        "filename": filename,
        "content": prepared.content,
        "validation": prepared.validation,
    })))
}

pub async fn handle_history(
    State(state): State<Arc<DesignerState>>,
    headers: HeaderMap,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<super::super::types::FileQuery>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let state_for_task = state.clone();
    let joined = tokio::task::spawn_blocking(move || {
        let mut conn = state_for_task
            .conn
            .get()
            .map_err(|error| db_failure(error))?;
        let scope = store::resolve_scope(&state_for_task, &mut conn, &headers, &user)?;
        store::list_history(
            &state_for_task,
            &mut conn,
            params.id.as_deref(),
            params.path.as_deref(),
            &scope,
        )
    })
    .await;
    match joined {
        Ok(Ok(items)) => Ok(Json(json!({ "ok": true, "items": items }))),
        Ok(Err(failure)) => Err(store_error(failure)),
        Err(error) => Err(store_error(db_failure(error))),
    }
}

pub async fn handle_history_restore(
    State(state): State<Arc<DesignerState>>,
    headers: HeaderMap,
    Extension(user): Extension<AuthenticatedUser>,
    Json(request): Json<HistoryRestoreRequest>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let state_for_task = state.clone();
    let joined = tokio::task::spawn_blocking(move || {
        let mut conn = state_for_task
            .conn
            .get()
            .map_err(|error| db_failure(error))?;
        let scope = store::resolve_scope(&state_for_task, &mut conn, &headers, &user)?;
        store::restore_history(
            &state_for_task,
            &mut conn,
            &request.change_id,
            request.dialog_id.as_deref(),
            &scope,
        )
    })
    .await;
    match joined {
        Ok(Ok(loaded)) => with_ok(&loaded).map_err(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "ok": false, "error_code": "serialization_error" })),
            )
        }),
        Ok(Err(failure)) => Err(store_error(failure)),
        Err(error) => Err(store_error(db_failure(error))),
    }
}

pub async fn handle_seed_fixture(
    State(state): State<Arc<DesignerState>>,
    headers: HeaderMap,
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let state_for_task = state.clone();
    let joined = tokio::task::spawn_blocking(move || {
        let mut conn = state_for_task
            .conn
            .get()
            .map_err(|error| db_failure(error))?;
        let scope = store::resolve_scope(&state_for_task, &mut conn, &headers, &user)?;
        store::seed_fixture_route(&state_for_task, &mut conn, &scope)
    })
    .await;
    match joined {
        Ok(Ok(report)) => Ok(Json(json!({
            "ok": true,
            "fixture": report.fixture,
            "branch_id": report.branch_id,
            "dialogs_inserted": report.dialogs_inserted,
            "dialogs_skipped": report.dialogs_skipped,
            "changes_inserted": report.changes_inserted,
            "changes_skipped": report.changes_skipped,
            "drive_written": report.drive_written,
            "drive_skipped": report.drive_skipped,
            "drive_failed": report.drive_failed,
        }))),
        Ok(Err(failure)) => Err(store_error(failure)),
        Err(error) => Err(store_error(db_failure(error))),
    }
}
