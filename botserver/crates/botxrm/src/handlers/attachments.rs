//! Deal attachments (#3071).
//!
//! A document is uploaded to Drive by the caller (`POST /api/files/upload`
//! with `scope: "bot"`); this module records the object so every collaborator
//! of the branch sees the same list on the deal and opens the same bytes.
//! Rows are branch-scoped: a deal id from another org resolves to 404 before
//! any row is returned.

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Text, Timestamptz, Uuid as SqlUuid};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

use crate::CrateState;

const MAX_ATTACHMENT_BYTES: i64 = 100 * 1024 * 1024;
const MAX_NAME_CHARS: usize = 200;
/// The registry row may only point at an object the deal owns. Writers upload
/// under `xrm/<deal>/`; `crm/<deal>/` stays accepted so attachments created
/// before the #3329 rename keep working. Anything else would let a caller
/// attach an unrelated object of the shared bucket to a deal.
fn is_deal_object_key(deal_id: Uuid, object_key: &str) -> bool {
    if object_key.len() > 512 {
        return false;
    }
    let key = object_key.to_ascii_lowercase();
    key.starts_with(&format!("xrm/{deal_id}/")) || key.starts_with(&format!("crm/{deal_id}/"))
}

/// Row shape returned by the attachment routes; public because the handlers
/// expose it in their response type.
#[derive(Debug, QueryableByName, Serialize)]
pub struct AttachmentRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    opportunity_id: Uuid,
    #[diesel(sql_type = Text)]
    name: String,
    #[diesel(sql_type = Text)]
    object_key: String,
    #[diesel(sql_type = Text)]
    mime: String,
    #[diesel(sql_type = BigInt)]
    size: i64,
    #[diesel(sql_type = Text)]
    uploaded_by: String,
    #[diesel(sql_type = Timestamptz)]
    created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, QueryableByName)]
struct CountRow {
    #[diesel(sql_type = BigInt)]
    n: i64,
}

#[derive(Debug, Deserialize)]
pub struct CreateAttachmentBody {
    name: String,
    path: String,
    #[serde(default)]
    mime: Option<String>,
    #[serde(default)]
    size: Option<i64>,
}

type ApiError = (StatusCode, String);

fn db_err<E: std::fmt::Display>(error: E) -> ApiError {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        format!("DB error: {error}"),
    )
}

/// The deal must exist in the caller's branch — a cross-org id is reported as
/// missing, never as an empty list (which would leak nothing but confirm the
/// id exists elsewhere).
fn deal_in_branch(
    conn: &mut diesel::PgConnection,
    deal_id: Uuid,
    branch_id: Uuid,
) -> Result<bool, ApiError> {
    let row: CountRow = diesel::sql_query(
        "SELECT COUNT(*)::bigint AS n FROM xrm_deals WHERE id = $1 AND branch_id = $2",
    )
    .bind::<SqlUuid, _>(deal_id)
    .bind::<SqlUuid, _>(branch_id)
    .get_result(conn)
    .map_err(db_err)?;
    Ok(row.n > 0)
}

fn scope_of(state: &CrateState, headers: &HeaderMap, conn: &mut diesel::PgConnection) -> Uuid {
    crate::scope::branch_from_jwt(headers, conn).unwrap_or_else(|| state.get_bot_context())
}

/// `GET /api/xrm/opportunities/:id/attachments`
pub async fn list_attachments(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(deal_id): Path<Uuid>,
) -> Result<Json<Vec<AttachmentRow>>, ApiError> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = scope_of(&state, &headers, &mut conn);
    if !deal_in_branch(&mut conn, deal_id, branch_id)? {
        return Err((StatusCode::NOT_FOUND, "Deal not found".to_string()));
    }
    let rows: Vec<AttachmentRow> = diesel::sql_query(
        "SELECT id, opportunity_id, name, object_key, mime, size, uploaded_by, created_at \
         FROM xrm_attachments WHERE opportunity_id = $1 AND branch_id = $2 \
         ORDER BY created_at DESC",
    )
    .bind::<SqlUuid, _>(deal_id)
    .bind::<SqlUuid, _>(branch_id)
    .load(&mut conn)
    .map_err(db_err)?;
    Ok(Json(rows))
}

/// `POST /api/xrm/opportunities/:id/attachments` — registers an object that
/// the caller already uploaded to Drive under `crm/<deal>/`.
pub async fn create_attachment(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(deal_id): Path<Uuid>,
    Json(body): Json<CreateAttachmentBody>,
) -> Result<Json<AttachmentRow>, ApiError> {
    let name = body.name.trim().to_string();
    if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
        return Err((
            StatusCode::BAD_REQUEST,
            "name must be 1-200 characters".to_string(),
        ));
    }
    let object_key = body.path.trim().to_string();
    if object_key.is_empty()
        || object_key.starts_with('/')
        || object_key.contains('\\')
        || object_key.split('/').any(|part| part == "..")
    {
        return Err((
            StatusCode::BAD_REQUEST,
            "invalid attachment path".to_string(),
        ));
    }
    if !is_deal_object_key(deal_id, &object_key) {
        return Err((
            StatusCode::BAD_REQUEST,
            "attachment path must live under xrm/<deal>/".to_string(),
        ));
    }
    let size = body.size.unwrap_or(0);
    if !(0..=MAX_ATTACHMENT_BYTES).contains(&size) {
        return Err((
            StatusCode::BAD_REQUEST,
            "attachment exceeds the 100 MB limit".to_string(),
        ));
    }
    let mime = body
        .mime
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty() && value.len() <= 120)
        .unwrap_or("application/octet-stream")
        .to_string();
    // The suite authenticates with an opaque session token, so the signed
    // SaaS JWT is only present on cloud calls: fall back to the session cache
    // before giving up, otherwise `uploaded_by` is always blank in the XRM.
    let uploaded_by = crate::scope::email_from_jwt(&headers)
        .or_else(|| crate::scope::email_from_session(&headers))
        .unwrap_or_default();

    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = scope_of(&state, &headers, &mut conn);
    if !deal_in_branch(&mut conn, deal_id, branch_id)? {
        return Err((StatusCode::NOT_FOUND, "Deal not found".to_string()));
    }
    let row: AttachmentRow = diesel::sql_query(
        "INSERT INTO xrm_attachments \
            (opportunity_id, branch_id, name, bucket, object_key, mime, size, uploaded_by) \
         VALUES ($1, $2, $3, '', $4, $5, $6, $7) \
         RETURNING id, opportunity_id, name, object_key, mime, size, uploaded_by, created_at",
    )
    .bind::<SqlUuid, _>(deal_id)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<Text, _>(&name)
    .bind::<Text, _>(&object_key)
    .bind::<Text, _>(&mime)
    .bind::<BigInt, _>(size)
    .bind::<Text, _>(&uploaded_by)
    .get_result(&mut conn)
    .map_err(db_err)?;
    Ok(Json(row))
}

/// `DELETE /api/xrm/opportunities/:id/attachments/:attachment_id` — removes
/// the registry row; the Drive object is left for the owner to delete from
/// Drive, where its own permissions apply.
pub async fn delete_attachment(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path((deal_id, attachment_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = scope_of(&state, &headers, &mut conn);
    if !deal_in_branch(&mut conn, deal_id, branch_id)? {
        return Err((StatusCode::NOT_FOUND, "Deal not found".to_string()));
    }
    let removed = diesel::sql_query(
        "DELETE FROM xrm_attachments \
         WHERE id = $1 AND opportunity_id = $2 AND branch_id = $3",
    )
    .bind::<SqlUuid, _>(attachment_id)
    .bind::<SqlUuid, _>(deal_id)
    .bind::<SqlUuid, _>(branch_id)
    .execute(&mut conn)
    .map_err(db_err)?;
    if removed == 0 {
        return Err((StatusCode::NOT_FOUND, "Attachment not found".to_string()));
    }
    Ok(Json(serde_json::json!({ "success": true })))
}

#[cfg(test)]
mod tests {
    use super::is_deal_object_key;
    use uuid::Uuid;

    #[test]
    fn deal_folder_is_accepted() {
        let deal = Uuid::from_u128(7);
        assert!(is_deal_object_key(
            deal,
            &format!("xrm/{deal}/1700000000-proposal.pdf")
        ));
        // Objects written before the #3329 rename keep resolving.
        assert!(is_deal_object_key(
            deal,
            &format!("crm/{deal}/1700000000-proposal.pdf")
        ));
    }

    #[test]
    fn other_deals_and_folders_are_refused() {
        let deal = Uuid::from_u128(7);
        let other = Uuid::from_u128(8);
        assert!(!is_deal_object_key(deal, &format!("crm/{other}/x.pdf")));
        assert!(!is_deal_object_key(deal, "users/abc/private.pdf"));
        assert!(!is_deal_object_key(deal, &format!("crm/{deal}")));
        assert!(!is_deal_object_key(deal, "crm/x/y.pdf"));
    }
}
