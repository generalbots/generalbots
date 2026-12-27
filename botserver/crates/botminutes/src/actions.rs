use axum::extract::{Json, Path};
use axum::http::{HeaderMap, StatusCode};
use chrono::{DateTime, Utc};
use diesel::RunQueryDsl;
use uuid::Uuid;

use crate::db;
use crate::storage::ensure_schema_sync;

fn resolve_branch(headers: &HeaderMap) -> Uuid {
    botcore::shared::tenant::branch_from_claims(headers).unwrap_or_else(Uuid::nil)
}

/// `GET /api/minutes/actions` — branch-scoped action items.
///
/// The legacy UI fragment decoded `due` as a `Date` even though the table keeps
/// it as `TIMESTAMPTZ`, so opening the Actions tab failed to deserialize any
/// row. This endpoint reads the real column type and returns ISO dates.
pub async fn list_actions(
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
        meeting_id: Option<Uuid>,
        #[diesel(sql_type = diesel::sql_types::Text)]
        title: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        owner: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
        due: Option<DateTime<Utc>>,
        #[diesel(sql_type = diesel::sql_types::Text)]
        priority: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        status: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        notes: Option<String>,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, meeting_id, title, owner, due, priority, status, notes \
         FROM minutes_actions WHERE branch_id = $1 \
         ORDER BY created_at DESC LIMIT 200",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    let items: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|r| {
            let (due, due_at) = match r.due {
                Some(d) => (
                    Some(d.format("%Y-%m-%d").to_string()),
                    Some(d.to_rfc3339()),
                ),
                None => (None, None),
            };
            serde_json::json!({
                "id": r.id,
                "meeting_id": r.meeting_id,
                "title": r.title,
                "owner": r.owner.unwrap_or_default(),
                "due": due,
                "due_at": due_at,
                "priority": r.priority,
                "status": r.status,
                "notes": r.notes.unwrap_or_default(),
            })
        })
        .collect();
    Ok(Json(serde_json::json!({ "items": items })))
}

/// `POST /api/minutes/actions/:id/done` — complete one action in the caller's
/// branch only.
pub async fn complete_action(
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let parsed = Uuid::parse_str(&id)
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid id: {e}")))?;
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let updated = diesel::sql_query(
        "UPDATE minutes_actions SET status = 'done' \
         WHERE id = $1 AND branch_id = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(parsed)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    if updated == 0 {
        return Err((StatusCode::NOT_FOUND, "Action not found".to_string()));
    }
    Ok(Json(serde_json::json!({ "ok": true, "id": parsed, "status": "done" })))
}
