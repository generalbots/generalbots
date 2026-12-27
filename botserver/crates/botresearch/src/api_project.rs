//! JSON `/api/research/:id` project and findings endpoints (#4543).

use super::*;
use axum::response::{IntoResponse, Response};
use diesel::OptionalExtension;
use diesel::sql_types::{Nullable, Text, Timestamptz, Uuid as DieselUuid};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

#[derive(Debug, Deserialize)]
pub struct FindingRequest {
    pub title: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub finding_type: Option<String>,
}

#[derive(Debug, QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct ProjectRow {
    #[diesel(sql_type = DieselUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    name: String,
    #[diesel(sql_type = Nullable<Text>)]
    description: Option<String>,
    #[diesel(sql_type = Text)]
    status: String,
    #[diesel(sql_type = Text)]
    tags: String,
    #[diesel(sql_type = Timestamptz)]
    created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct FindingRow {
    #[diesel(sql_type = DieselUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    title: String,
    #[diesel(sql_type = Text)]
    content: String,
    #[diesel(sql_type = Text)]
    finding_type: String,
    #[diesel(sql_type = Timestamptz)]
    created_at: chrono::DateTime<chrono::Utc>,
}

fn project_scope_clause(scope: &Option<ResearchScope>) -> String {
    match scope {
        Some(value) => format!(" AND branch_id = '{}'", value.branch_id),
        None => " AND 1 = 0".to_string(),
    }
}

/// `GET /api/research/:id` — research project with findings.
pub async fn handle_get_project<S: ResearchState>(
    State(state): State<Arc<S>>,
    headers: axum::http::HeaderMap,
    Path(project_id): Path<String>,
) -> Response {
    let Ok(project_uuid) = Uuid::parse_str(project_id.trim()) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "error-http-400" })),
        )
            .into_response();
    };
    let scope = state.resolve_scope(&headers);
    if scope.is_none() {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "error-http-404" })),
        )
            .into_response();
    }
    let clause = project_scope_clause(&scope);
    let conn = state.db_pool().clone();
    let result = tokio::task::spawn_blocking(move || {
        let mut db_conn = match conn.get() {
            Ok(conn) => conn,
            Err(error) => {
                log::error!("Research project pool error: {error}");
                return None;
            }
        };
        let project = diesel::sql_query(format!(
            "SELECT id, name, description, status, tags, created_at \
             FROM research_projects WHERE id = $1{}",
            clause
        ))
        .bind::<DieselUuid, _>(project_uuid)
        .get_result::<ProjectRow>(&mut db_conn)
        .optional()
        .ok()
        .flatten()?;
        let findings = diesel::sql_query(
            "SELECT id, title, content, finding_type, created_at \
             FROM research_findings WHERE project_id = $1 ORDER BY created_at DESC LIMIT 100",
        )
        .bind::<DieselUuid, _>(project_uuid)
        .load::<FindingRow>(&mut db_conn)
        .unwrap_or_else(|error| {
            log::warn!("Research findings query failed: {error}");
            Vec::new()
        });
        Some((project, findings))
    })
    .await
    .unwrap_or(None);
    let Some((project, findings)) = result else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "error-http-404" })),
        )
            .into_response();
    };
    let findings_json: Vec<Value> = findings
        .into_iter()
        .map(|finding| {
            json!({
                "id": finding.id,
                "title": finding.title,
                "content": finding.content,
                "finding_type": finding.finding_type,
                "created_at": finding.created_at,
            })
        })
        .collect();
    Json(json!({
        "id": project.id,
        "name": project.name,
        "title": project.name,
        "description": project.description,
        "status": project.status,
        "tags": project.tags,
        "created_at": project.created_at,
        "findings": findings_json,
        "findings_count": findings_json.len(),
        "sources_count": 0,
        "insights_count": findings_json.len(),
        "progress": 0,
    }))
    .into_response()
}

/// `POST /api/research/:id/findings` — add a finding to a scoped project.
pub async fn handle_add_finding<S: ResearchState>(
    State(state): State<Arc<S>>,
    headers: axum::http::HeaderMap,
    Path(project_id): Path<String>,
    Json(payload): Json<FindingRequest>,
) -> Response {
    let Ok(project_uuid) = Uuid::parse_str(project_id.trim()) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "error-http-400" })),
        )
            .into_response();
    };
    let Some(scope) = state.resolve_scope(&headers) else {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "error-permission-denied" })),
        )
            .into_response();
    };
    if payload.title.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "error-http-400" })),
        )
            .into_response();
    }
    let clause = project_scope_clause(&Some(scope));
    let conn = state.db_pool().clone();
    let created = tokio::task::spawn_blocking(move || {
        let mut db_conn = conn.get().ok()?;
        let exists = diesel::sql_query(format!(
            "SELECT id, name, description, status, tags, created_at \
             FROM research_projects WHERE id = $1{}",
            clause
        ))
        .bind::<DieselUuid, _>(project_uuid)
        .get_result::<ProjectRow>(&mut db_conn)
        .optional()
        .ok()
        .flatten()
        .is_some();
        if !exists {
            return None;
        }
        let id = Uuid::new_v4();
        let finding_type = payload
            .finding_type
            .unwrap_or_else(|| "note".to_string());
        let inserted = diesel::sql_query(
            "INSERT INTO research_findings \
             (id, project_id, title, content, finding_type, supporting_sources, \
              related_findings, status, created_by, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, '[]'::jsonb, '[]'::jsonb, 'draft', $6, NOW(), NOW())",
        )
        .bind::<DieselUuid, _>(id)
        .bind::<DieselUuid, _>(project_uuid)
        .bind::<Text, _>(payload.title.trim())
        .bind::<Text, _>(payload.content.trim())
        .bind::<Text, _>(finding_type)
        .bind::<DieselUuid, _>(Uuid::nil())
        .execute(&mut db_conn)
        .ok();
        inserted.map(|_| id)
    })
    .await
    .unwrap_or(None);
    match created {
        Some(id) => Json(json!({ "ok": true, "id": id })).into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "error-http-404" })),
        )
            .into_response(),
    }
}
