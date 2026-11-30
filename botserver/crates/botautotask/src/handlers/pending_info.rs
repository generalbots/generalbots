//! `/api/pending-info/:id` — the pending-information detail the Tasks app
//! opens when a "needs input" item is selected.
//!
//! The row belongs to a bot; the caller's branch comes from the signed claims,
//! so a pending item of another tenant resolves as missing. The filled value
//! is never returned: the app only renders the field label, type and reason.

use super::*;
use axum::http::HeaderMap;
use diesel::sql_types::{Bool, Nullable, Timestamptz};

#[derive(diesel::QueryableByName)]
struct PendingRow {
    #[diesel(sql_type = DieselUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    field_label: String,
    #[diesel(sql_type = Text)]
    field_type: String,
    #[diesel(sql_type = Nullable<Text>)]
    reason: Option<String>,
    #[diesel(sql_type = Text)]
    config_key: String,
    #[diesel(sql_type = Bool)]
    is_filled: bool,
    #[diesel(sql_type = Text)]
    app_name: String,
    #[diesel(sql_type = Timestamptz)]
    created_at: chrono::DateTime<chrono::Utc>,
}

pub async fn get_pending_info(
    State(api): State<Arc<AutoTaskApi>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (axum::http::StatusCode, String)> {
    let parsed = Uuid::parse_str(&id).map_err(|e| {
        (
            axum::http::StatusCode::BAD_REQUEST,
            format!("Invalid id '{id}': {e}"),
        )
    })?;
    let branch = botcore::shared::tenant::branch_from_claims(&headers);
    let pool = api.state().db_pool().clone();
    let row = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|e| format!("Pool error: {e}"))?;
        diesel::sql_query(
            "SELECT p.id, p.field_label, p.field_type, p.reason, p.config_key, \
                    p.is_filled, b.name AS app_name, p.created_at \
             FROM pending_info p JOIN bots b ON b.id = p.bot_id \
             WHERE p.id = $1 AND ($2::uuid IS NULL OR b.branch_id = $2)",
        )
        .bind::<DieselUuid, _>(parsed)
        .bind::<Nullable<DieselUuid>, _>(branch)
        .get_result::<PendingRow>(&mut conn)
        .optional()
        .map_err(|e| format!("Query failed: {e}"))
    })
    .await
    .map_err(|e| {
        (
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            format!("Task join error: {e}"),
        )
    })?
    .map_err(|e| {
        (
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            format!("Pending info lookup failed: {e}"),
        )
    })?;

    let Some(row) = row else {
        return Err((
            axum::http::StatusCode::NOT_FOUND,
            "Pending info not found".to_string(),
        ));
    };
    Ok(Json(serde_json::json!({
        "id": row.id,
        "field_label": row.field_label,
        "field_type": row.field_type,
        "reason": row.reason,
        "config_key": row.config_key,
        "is_filled": row.is_filled,
        "app_name": row.app_name,
        "created_at": row.created_at.to_rfc3339(),
    })))
}
