use axum::extract::{Json, Path};
use axum::http::{HeaderMap, StatusCode};
use diesel::RunQueryDsl;
use uuid::Uuid;

use crate::db;
use crate::storage::ensure_schema_sync;

fn resolve_branch(headers: &HeaderMap) -> Uuid {
    botcore::shared::tenant::branch_from_claims(headers).unwrap_or_else(Uuid::nil)
}

/// `POST /api/minutes/documents/:id/approve` — approve one minutes document
/// in the caller's branch and bump its review version.
pub async fn approve_document(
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
    #[derive(diesel::QueryableByName)]
    struct VersionRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        version: i64,
    }
    let rows: Vec<VersionRow> = diesel::sql_query(
        "UPDATE minutes_documents \
         SET status = 'approved', version = version + 1, updated_at = NOW() \
         WHERE id = $1 AND branch_id = $2 RETURNING version",
    )
    .bind::<diesel::sql_types::Uuid, _>(parsed)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    let Some(row) = rows.into_iter().next() else {
        return Err((StatusCode::NOT_FOUND, "Document not found".to_string()));
    };
    Ok(Json(serde_json::json!({
        "ok": true, "success": true, "id": parsed,
        "status": "approved", "version": row.version,
    })))
}
