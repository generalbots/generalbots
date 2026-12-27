//! Vault audit-trail read handlers (#4784).
//!
//! Metadata remains tenant-scoped: an item's events are readable only by
//! callers who can view that item, and the organization feed hides other
//! people's rows from non-administrators. IP addresses are never returned.

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Extension;
use axum::Json;
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Bool, Jsonb, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use botcore::shared::state::AppState;
use botsecurity::auth::AuthenticatedUser;

use super::acl::{access_for, load_item};
use super::models::{caller_org, db_error, error, ApiError};

const EVENT_SELECT: &str = "SELECT e.id, e.item_id, COALESCE(v.name, '') AS item_name, \
    e.actor_user_id, COALESCE(u.username, '') AS actor_username, e.actor_email, \
    e.action, e.allowed, e.reason, e.metadata, e.created_at \
    FROM vault_item_events e \
    LEFT JOIN vault_items v ON v.id = e.item_id AND v.org_id = e.org_id \
    LEFT JOIN users u ON u.id = e.actor_user_id";

#[derive(Debug, QueryableByName)]
struct EventRow {
    #[diesel(sql_type = BigInt)]
    id: i64,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    item_id: Option<Uuid>,
    #[diesel(sql_type = Text)]
    item_name: String,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    actor_user_id: Option<Uuid>,
    #[diesel(sql_type = Text)]
    actor_username: String,
    #[diesel(sql_type = Nullable<Text>)]
    actor_email: Option<String>,
    #[diesel(sql_type = Text)]
    action: String,
    #[diesel(sql_type = Bool)]
    allowed: bool,
    #[diesel(sql_type = Nullable<Text>)]
    reason: Option<String>,
    #[diesel(sql_type = Jsonb)]
    metadata: Value,
    #[diesel(sql_type = Timestamptz)]
    created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct VaultEventResponse {
    pub id: i64,
    pub item_id: Option<Uuid>,
    pub item_name: String,
    pub actor_user_id: Option<Uuid>,
    pub actor_username: String,
    pub actor_email: Option<String>,
    pub action: String,
    pub allowed: bool,
    pub reason: Option<String>,
    pub metadata: Value,
    pub created_at: DateTime<Utc>,
}

impl From<EventRow> for VaultEventResponse {
    fn from(row: EventRow) -> Self {
        Self {
            id: row.id,
            item_id: row.item_id,
            item_name: row.item_name,
            actor_user_id: row.actor_user_id,
            actor_username: row.actor_username,
            actor_email: row.actor_email,
            action: row.action,
            allowed: row.allowed,
            reason: row.reason,
            metadata: row.metadata,
            created_at: row.created_at,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct EventQuery {
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

fn bounds(query: &EventQuery) -> (i64, i64) {
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let offset = query.offset.unwrap_or(0).clamp(0, 100_000);
    (limit, offset)
}

pub async fn list_item_events(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(item_id): Path<Uuid>,
    Query(query): Query<EventQuery>,
) -> Result<Json<Value>, ApiError> {
    let org = caller_org(&user);
    let mut conn = state.conn.get().map_err(db_error)?;
    let item = load_item(&mut conn, org, item_id)?
        .ok_or_else(|| error(StatusCode::NOT_FOUND, "not_found"))?;
    let access = access_for(&mut conn, &item, &user)?;
    if !access.can_view {
        // Cross-role existence must stay indistinguishable from a missing item.
        return Err(error(StatusCode::NOT_FOUND, "not_found"));
    }
    let (limit, offset) = bounds(&query);
    let sql = format!(
        "{EVENT_SELECT} WHERE e.org_id = $1 AND e.item_id = $2 \
         ORDER BY e.created_at DESC, e.id DESC LIMIT $3 OFFSET $4"
    );
    let rows: Vec<EventRow> = diesel::sql_query(sql)
        .bind::<SqlUuid, _>(org)
        .bind::<SqlUuid, _>(item_id)
        .bind::<BigInt, _>(limit)
        .bind::<BigInt, _>(offset)
        .load(&mut conn)
        .map_err(db_error)?;
    let events: Vec<VaultEventResponse> = rows.into_iter().map(VaultEventResponse::from).collect();
    Ok(Json(json!({
        "item_id": item_id,
        "events": events,
        "limit": limit,
        "offset": offset,
    })))
}

pub async fn list_events(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(query): Query<EventQuery>,
) -> Result<Json<Value>, ApiError> {
    let org = caller_org(&user);
    let admin = user.is_admin();
    let user_id = user.user_id;
    let mut conn = state.conn.get().map_err(db_error)?;
    let (limit, offset) = bounds(&query);
    let sql = format!(
        "{EVENT_SELECT} WHERE e.org_id = $1 \
           AND ($2 \
             OR e.actor_user_id = $3 \
             OR (e.item_id IS NOT NULL AND EXISTS ( \
                SELECT 1 FROM vault_items own \
                WHERE own.id = e.item_id AND own.org_id = e.org_id \
                  AND (own.owner_user_id = $3 OR EXISTS ( \
                     SELECT 1 FROM vault_item_shares s \
                     WHERE s.item_id = own.id AND s.user_id = $3)))) ) \
         ORDER BY e.created_at DESC, e.id DESC LIMIT $4 OFFSET $5"
    );
    let rows: Vec<EventRow> = diesel::sql_query(sql)
        .bind::<SqlUuid, _>(org)
        .bind::<Bool, _>(admin)
        .bind::<SqlUuid, _>(user_id)
        .bind::<BigInt, _>(limit)
        .bind::<BigInt, _>(offset)
        .load(&mut conn)
        .map_err(db_error)?;
    let events: Vec<VaultEventResponse> = rows.into_iter().map(VaultEventResponse::from).collect();
    Ok(Json(json!({
        "events": events,
        "limit": limit,
        "offset": offset,
        "org_wide": admin,
    })))
}
