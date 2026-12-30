//! Personal note groups and board view preferences.

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::Json,
    Extension,
};
use diesel::prelude::*;
use diesel::sql_types::{Bool, Text, Uuid as SqlUuid};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

use botcore::shared::state::AppState;
use crate::security::auth::AuthenticatedUser;

use super::access::*;
use super::model::*;

#[derive(Debug, Deserialize)]
pub struct CreateGroupBody {
    #[serde(default)]
    pub name: String,
}

fn duplicate_group(current: Value) -> NoteError {
    (
        StatusCode::CONFLICT,
        Json(json!({
            "error": "A group with that name already exists",
            "code": "notes_group_duplicate",
            "current": current,
        })),
    )
}

/// `GET /api/notes/groups` — only the caller's personal groups.
pub async fn list_groups_handler(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
) -> Result<Json<Value>, NoteError> {
    let mut conn = state.conn.get().map_err(db_error)?;
    let who = caller(&user, &headers, &mut conn)?;
    let groups = list_groups(&mut conn, &who)?;
    Ok(Json(json!({ "groups": groups })))
}

/// `POST /api/notes/groups` — create a personal group.
pub async fn create_group(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Json(body): Json<CreateGroupBody>,
) -> Result<Json<Value>, NoteError> {
    let name = clean_group_name(&body.name)?;
    let mut conn = state.conn.get().map_err(db_error)?;
    let who = caller(&user, &headers, &mut conn)?;
    let existing = diesel::sql_query(
        "SELECT id::text AS id, name, version, updated_at FROM app_note_groups \
         WHERE owner_user_id = $1 AND org_id = $2 AND branch_id = $3 \
           AND lower(name) = lower($4) LIMIT 1",
    )
    .bind::<SqlUuid, _>(who.user_id)
    .bind::<SqlUuid, _>(who.org_id)
    .bind::<SqlUuid, _>(who.branch_id)
    .bind::<Text, _>(&name)
    .load::<GroupRow>(&mut conn)
    .map_err(db_error)?;
    if let Some(row) = existing.into_iter().next() {
        return Err(duplicate_group(group_json(row)));
    }
    let inserted = diesel::sql_query(
        "INSERT INTO app_note_groups (owner_id, name, owner_user_id, org_id, branch_id) \
         VALUES ($1, $2, $3, $4, $5) \
         ON CONFLICT DO NOTHING \
         RETURNING id::text AS id, name, version, updated_at",
    )
    .bind::<Text, _>(&who.scope_key)
    .bind::<Text, _>(&name)
    .bind::<SqlUuid, _>(who.user_id)
    .bind::<SqlUuid, _>(who.org_id)
    .bind::<SqlUuid, _>(who.branch_id)
    .load::<GroupRow>(&mut conn)
    .map_err(db_error)?
    .into_iter()
    .next();
    let row = match inserted {
        Some(row) => row,
        None => return Err(not_found()),
    };
    Ok(Json(json!({ "ok": true, "group": group_json(row) })))
}

#[derive(Debug, Deserialize)]
pub struct UpdateGroupBody {
    #[serde(default)]
    pub name: String,
}

fn group_for_owner(
    conn: &mut PgConnection,
    group_pk: Uuid,
    who: &Caller,
) -> Result<GroupRow, NoteError> {
    let rows = diesel::sql_query(
        "SELECT id::text AS id, name, version, updated_at FROM app_note_groups \
         WHERE id = $1 AND owner_user_id = $2 AND org_id = $3 AND branch_id = $4",
    )
    .bind::<SqlUuid, _>(group_pk)
    .bind::<SqlUuid, _>(who.user_id)
    .bind::<SqlUuid, _>(who.org_id)
    .bind::<SqlUuid, _>(who.branch_id)
    .load::<GroupRow>(conn)
    .map_err(db_error)?;
    rows.into_iter().next().ok_or_else(not_found)
}

/// `PATCH /api/notes/groups/:id` — rename a personal group.
pub async fn update_group(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(group_id): Path<String>,
    Json(body): Json<UpdateGroupBody>,
) -> Result<Json<Value>, NoteError> {
    let name = clean_group_name(&body.name)?;
    let group_pk = Uuid::parse_str(&group_id).map_err(|_| not_found())?;
    let mut conn = state.conn.get().map_err(db_error)?;
    let who = caller(&user, &headers, &mut conn)?;
    group_for_owner(&mut conn, group_pk, &who)?;
    let duplicate = diesel::sql_query(
        "SELECT id::text AS id, name, version, updated_at FROM app_note_groups \
         WHERE owner_user_id = $1 AND org_id = $2 AND branch_id = $3 \
           AND lower(name) = lower($4) AND id <> $5 LIMIT 1",
    )
    .bind::<SqlUuid, _>(who.user_id)
    .bind::<SqlUuid, _>(who.org_id)
    .bind::<SqlUuid, _>(who.branch_id)
    .bind::<Text, _>(&name)
    .bind::<SqlUuid, _>(group_pk)
    .load::<GroupRow>(&mut conn)
    .map_err(db_error)?;
    if let Some(row) = duplicate.into_iter().next() {
        return Err(duplicate_group(group_json(row)));
    }
    let rows = diesel::sql_query(
        "UPDATE app_note_groups SET name = $4, version = version + 1, updated_at = NOW() \
         WHERE id = $1 AND owner_user_id = $2 AND org_id = $3 AND branch_id = $5 \
         RETURNING id::text AS id, name, version, updated_at",
    )
    .bind::<SqlUuid, _>(group_pk)
    .bind::<SqlUuid, _>(who.user_id)
    .bind::<SqlUuid, _>(who.org_id)
    .bind::<Text, _>(&name)
    .bind::<SqlUuid, _>(who.branch_id)
    .load::<GroupRow>(&mut conn)
    .map_err(db_error)?;
    let row = rows.into_iter().next().ok_or_else(not_found)?;
    Ok(Json(json!({ "ok": true, "group": group_json(row) })))
}

/// `DELETE /api/notes/groups/:id` — dissolve; notes move to Ungrouped.
pub async fn delete_group(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(group_id): Path<String>,
) -> Result<Json<Value>, NoteError> {
    let group_pk = Uuid::parse_str(&group_id).map_err(|_| not_found())?;
    let mut conn = state.conn.get().map_err(db_error)?;
    let who = caller(&user, &headers, &mut conn)?;
    let deleted = diesel::sql_query(
        "DELETE FROM app_note_groups WHERE id = $1 AND owner_user_id = $2 \
         AND org_id = $3 AND branch_id = $4 RETURNING id::text AS id",
    )
    .bind::<SqlUuid, _>(group_pk)
    .bind::<SqlUuid, _>(who.user_id)
    .bind::<SqlUuid, _>(who.org_id)
    .bind::<SqlUuid, _>(who.branch_id)
    .load::<IdRow>(&mut conn)
    .map_err(db_error)?;
    if deleted.is_empty() {
        return Err(not_found());
    }
    diesel::sql_query(
        "UPDATE app_note_user_prefs SET selected_group_id = 'ungrouped', \
            version = version + 1, updated_at = NOW() \
         WHERE owner_user_id = $1 AND org_id = $2 AND branch_id = $3 AND selected_group_id = $4",
    )
    .bind::<SqlUuid, _>(who.user_id)
    .bind::<SqlUuid, _>(who.org_id)
    .bind::<SqlUuid, _>(who.branch_id)
    .bind::<Text, _>(&group_id)
    .execute(&mut conn)
    .map_err(db_error)?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Debug, Deserialize)]
pub struct UpdatePreferencesBody {
    pub view_mode: Option<String>,
    pub hidden: Option<bool>,
    pub selected_group_id: Option<String>,
}

/// `GET /api/notes/preferences` — board view mode, hidden flag and filter.
pub async fn get_preferences(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
) -> Result<Json<Value>, NoteError> {
    let mut conn = state.conn.get().map_err(db_error)?;
    let who = caller(&user, &headers, &mut conn)?;
    let preferences = load_prefs(&mut conn, &who)?;
    Ok(Json(json!({ "preferences": preferences })))
}

/// `PATCH /api/notes/preferences` — update from current row or defaults.
pub async fn update_preferences(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Json(body): Json<UpdatePreferencesBody>,
) -> Result<Json<Value>, NoteError> {
    let mut conn = state.conn.get().map_err(db_error)?;
    let who = caller(&user, &headers, &mut conn)?;
    let current = load_prefs(&mut conn, &who)?;
    let view_mode = match body.view_mode.as_deref() {
        None => current["view_mode"].as_str().unwrap_or("board").to_string(),
        Some(value @ ("board" | "list")) => value.to_string(),
        Some(_) => {
            return Err(bad_request(
                "notes_invalid_view_mode",
                "View mode must be board or list",
            ))
        }
    };
    let hidden = body
        .hidden
        .unwrap_or_else(|| current["hidden"].as_bool().unwrap_or(false));
    let selected = match body.selected_group_id.as_deref() {
        None => current["selected_group_id"]
            .as_str()
            .unwrap_or("all")
            .to_string(),
        Some(value) if matches!(value, "all" | "ungrouped") => value.to_string(),
        Some(value) => {
            let group_pk = Uuid::parse_str(value).map_err(|_| {
                bad_request("notes_invalid_group", "Selected group was not found")
            })?;
            let exists = diesel::sql_query(
                "SELECT id::text AS id FROM app_note_groups WHERE id = $1 \
                 AND owner_user_id = $2 AND org_id = $3 AND branch_id = $4",
            )
            .bind::<SqlUuid, _>(group_pk)
            .bind::<SqlUuid, _>(who.user_id)
            .bind::<SqlUuid, _>(who.org_id)
            .bind::<SqlUuid, _>(who.branch_id)
            .load::<IdRow>(&mut conn)
            .map_err(db_error)?;
            if exists.is_empty() {
                return Err(bad_request(
                    "notes_invalid_group",
                    "Selected group was not found",
                ));
            }
            value.to_string()
        }
    };
    let rows = diesel::sql_query(
        "INSERT INTO app_note_user_prefs \
            (owner_id, view_mode, hidden, selected_group_id, owner_user_id, org_id, branch_id) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) \
         ON CONFLICT (owner_id) DO UPDATE SET \
            view_mode = EXCLUDED.view_mode, hidden = EXCLUDED.hidden, \
            selected_group_id = EXCLUDED.selected_group_id, \
            owner_user_id = EXCLUDED.owner_user_id, org_id = EXCLUDED.org_id, branch_id = EXCLUDED.branch_id, \
            version = app_note_user_prefs.version + 1, updated_at = NOW() \
         RETURNING view_mode, hidden, selected_group_id, version, updated_at",
    )
    .bind::<Text, _>(&who.scope_key)
    .bind::<Text, _>(&view_mode)
    .bind::<Bool, _>(hidden)
    .bind::<Text, _>(&selected)
    .bind::<SqlUuid, _>(who.user_id)
    .bind::<SqlUuid, _>(who.org_id)
    .bind::<SqlUuid, _>(who.branch_id)
    .load::<PrefsRow>(&mut conn)
    .map_err(db_error)?;
    let row = rows.into_iter().next().ok_or_else(|| db_error("prefs upsert returned no row"))?;
    Ok(Json(json!({ "ok": true, "preferences": prefs_json(row) })))
}

/// `PUT`/`POST` aliases keep older clients that only sent PATCH working.
pub async fn put_preferences(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    body: Json<UpdatePreferencesBody>,
) -> Result<Json<Value>, NoteError> {
    update_preferences(State(state), Extension(user), headers, body).await
}
