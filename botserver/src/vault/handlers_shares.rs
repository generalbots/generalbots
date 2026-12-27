//! Vault sharing handlers (#4784): share, list shares and revoke a share.
//!
//! Only owners and administrators (`can_manage`) can change sharing. Listing
//! and revoking stay within the caller's organization through `load_item`.

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Extension;
use axum::Json;
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{Text, Timestamptz, Uuid as SqlUuid};
use serde::Serialize;
use serde_json::{json, Value};
use uuid::Uuid;

use botcore::shared::state::AppState;
use botsecurity::auth::AuthenticatedUser;

use super::acl::{access_for, load_item};
use super::models::{
    audit, caller_org, db_error, error, request_ip, valid_share_role, ApiError, AuditEvent,
    ShareRequest,
};

#[derive(Debug, QueryableByName)]
struct IdRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

#[derive(Debug, QueryableByName)]
struct ShareRow {
    #[diesel(sql_type = SqlUuid)]
    user_id: Uuid,
    #[diesel(sql_type = Text)]
    username: String,
    #[diesel(sql_type = Text)]
    email: String,
    #[diesel(sql_type = Text)]
    role: String,
    #[diesel(sql_type = Timestamptz)]
    created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct ShareResponse {
    pub user_id: Uuid,
    pub username: String,
    pub email: String,
    pub role: String,
    pub created_at: DateTime<Utc>,
}

fn active_user_exists(conn: &mut PgConnection, user_id: Uuid) -> Result<bool, diesel::result::Error> {
    let rows: Vec<IdRow> = diesel::sql_query(
        "SELECT id FROM users WHERE id = $1 AND is_active = TRUE LIMIT 1",
    )
    .bind::<SqlUuid, _>(user_id)
    .load(conn)?;
    Ok(rows.into_iter().next().map(|row| row.id == user_id).unwrap_or(false))
}

pub async fn share_item(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(item_id): Path<Uuid>,
    headers: HeaderMap,
    Json(req): Json<ShareRequest>,
) -> Result<Json<Value>, ApiError> {
    let org = caller_org(&user);
    let mut conn = state.conn.get().map_err(db_error)?;
    let item = load_item(&mut conn, org, item_id)?
        .ok_or_else(|| error(StatusCode::NOT_FOUND, "not_found"))?;
    let access = access_for(&mut conn, &item, &user)?;
    if !access.can_manage {
        return Err(error(StatusCode::FORBIDDEN, "forbidden"));
    }
    if req.user_id == item.owner_user_id || req.user_id == user.user_id {
        return Err(error(StatusCode::BAD_REQUEST, "invalid_request"));
    }
    let role = req.role.unwrap_or_else(|| "viewer".to_string());
    if !valid_share_role(&role) {
        return Err(error(StatusCode::BAD_REQUEST, "invalid_request"));
    }
    if !active_user_exists(&mut conn, req.user_id).map_err(db_error)? {
        return Err(error(StatusCode::NOT_FOUND, "user_not_found"));
    }
    diesel::sql_query(
        "INSERT INTO vault_item_shares (item_id, user_id, role) VALUES ($1, $2, $3) \
         ON CONFLICT (item_id, user_id) DO UPDATE SET role = EXCLUDED.role",
    )
    .bind::<SqlUuid, _>(item_id)
    .bind::<SqlUuid, _>(req.user_id)
    .bind::<Text, _>(&role)
    .execute(&mut conn)
    .map_err(db_error)?;

    audit(
        &mut conn,
        AuditEvent {
            item_id: Some(item_id),
            org_id: org,
            user: Some(&user),
            action: "share",
            allowed: true,
            reason: None,
            ip: request_ip(&headers).as_deref(),
            metadata: json!({ "target_user_id": req.user_id, "role": role }),
        },
    );
    Ok(Json(
        json!({ "item_id": item_id, "user_id": req.user_id, "role": role }),
    ))
}

pub async fn list_shares(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(item_id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    let org = caller_org(&user);
    let mut conn = state.conn.get().map_err(db_error)?;
    let item = load_item(&mut conn, org, item_id)?
        .ok_or_else(|| error(StatusCode::NOT_FOUND, "not_found"))?;
    let access = access_for(&mut conn, &item, &user)?;
    if !access.can_manage {
        return Err(error(StatusCode::FORBIDDEN, "forbidden"));
    }
    let rows: Vec<ShareRow> = diesel::sql_query(
        "SELECT s.user_id, COALESCE(u.username, '') AS username, \
                COALESCE(u.email, '') AS email, s.role, s.created_at \
         FROM vault_item_shares s LEFT JOIN users u ON u.id = s.user_id \
         WHERE s.item_id = $1 ORDER BY s.created_at ASC, s.user_id ASC",
    )
    .bind::<SqlUuid, _>(item_id)
    .load(&mut conn)
    .map_err(db_error)?;
    let shares: Vec<ShareResponse> = rows
        .into_iter()
        .map(|row| ShareResponse {
            user_id: row.user_id,
            username: row.username,
            email: row.email,
            role: row.role,
            created_at: row.created_at,
        })
        .collect();
    Ok(Json(json!({ "item_id": item_id, "shares": shares })))
}

pub async fn revoke_share(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((item_id, target_user_id)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let org = caller_org(&user);
    let mut conn = state.conn.get().map_err(db_error)?;
    let item = load_item(&mut conn, org, item_id)?
        .ok_or_else(|| error(StatusCode::NOT_FOUND, "not_found"))?;
    let access = access_for(&mut conn, &item, &user)?;
    if !access.can_manage {
        return Err(error(StatusCode::FORBIDDEN, "forbidden"));
    }
    let removed = diesel::sql_query(
        "DELETE FROM vault_item_shares WHERE item_id = $1 AND user_id = $2",
    )
    .bind::<SqlUuid, _>(item_id)
    .bind::<SqlUuid, _>(target_user_id)
    .execute(&mut conn)
    .map_err(db_error)?;
    if removed > 0 {
        audit(
            &mut conn,
            AuditEvent {
                item_id: Some(item_id),
                org_id: org,
                user: Some(&user),
                action: "revoke_share",
                allowed: true,
                reason: None,
                ip: request_ip(&headers).as_deref(),
                metadata: json!({ "target_user_id": target_user_id }),
            },
        );
    }
    Ok(Json(json!({
        "item_id": item_id,
        "user_id": target_user_id,
        "revoked": removed > 0,
    })))
}
