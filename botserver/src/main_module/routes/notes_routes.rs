//! Sticky notes (#3038).
//!
//! Notes were stored only in `localStorage`, so a note could never be seen by
//! a colleague and nothing survived a browser profile change. They now live in
//! `app_notes` (owner + branch-agnostic owner id) and are shared through the
//! same `resource_permissions` grants the rest of the suite uses
//! (`resource_type = "note"`): `viewer`/`commenter` can read, `editor` can
//! write, and only the owner may delete.
//!
//! Raw SQL keeps this module independent of the Diesel schema crate; the table
//! is created by migration `6.9.7-app-notes`.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::Json,
    routing::{get, patch},
    Extension, Router,
};
use diesel::prelude::*;
use diesel::sql_types::{Bool, Double, Integer, Nullable, Text};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

use crate::security::auth::AuthenticatedUser;
use botcore::shared::state::AppState;

#[path = "notes_preferences.rs"]
mod preferences;

type NoteError = (StatusCode, Json<Value>);

#[derive(QueryableByName)]
struct NoteRow {
    #[diesel(sql_type = Text)]
    id: String,
    #[diesel(sql_type = Text)]
    owner_id: String,
    #[diesel(sql_type = Text)]
    body: String,
    #[diesel(sql_type = Text)]
    color: String,
    #[diesel(sql_type = Nullable<Integer>)]
    pos_x: Option<i32>,
    #[diesel(sql_type = Nullable<Integer>)]
    pos_y: Option<i32>,
    #[diesel(sql_type = Double)]
    ts: f64,
    #[diesel(sql_type = Bool)]
    mine: bool,
    #[diesel(sql_type = Nullable<Text>)]
    role: Option<String>,
}

#[derive(QueryableByName)]
struct CreatedRow {
    #[diesel(sql_type = Text)]
    id: String,
    #[diesel(sql_type = Double)]
    ts: f64,
}

#[derive(QueryableByName)]
struct OwnerRow {
    #[diesel(sql_type = Text)]
    owner_id: String,
}

#[derive(QueryableByName)]
struct RoleRow {
    #[diesel(sql_type = Text)]
    role: String,
}

struct Caller {
    key: String,
    email: String,
    uuid: String,
}

fn caller(user: &AuthenticatedUser) -> Option<Caller> {
    let email = user.email.clone().unwrap_or_else(Default::default);
    let uuid = if user.user_id.is_nil() {
        String::new()
    } else {
        user.user_id.to_string()
    };
    if uuid.is_empty() && (email.trim().is_empty() || email == "session-user") {
        return None;
    }
    let key = if email.trim().is_empty() || email == "session-user" {
        uuid.clone()
    } else {
        email.clone()
    };
    Some(Caller { key, email, uuid })
}

fn unauthorized() -> NoteError {
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({ "error": "Authentication required", "code": "notes_unauthenticated" })),
    )
}

fn db_error(e: impl std::fmt::Display) -> NoteError {
    botlog::safe_error!("notes: database error: {e}");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({ "error": "Could not complete the notes request" })),
    )
}

fn forbidden() -> NoteError {
    (
        StatusCode::FORBIDDEN,
        Json(json!({
            "error": "This note does not allow this action",
            "code": "notes_acl_denied",
            "reason": "insufficient-role",
        })),
    )
}

/// Reads the caller's grant role for a note. `None` when the note does not
/// exist or the caller has no grant.
fn grant_role(conn: &mut PgConnection, note_id: &str, who: &Caller) -> Option<String> {
    diesel::sql_query(
        "SELECT role FROM resource_permissions \
         WHERE resource_type = 'note' AND resource_id = $1 \
           AND lower(btrim(grantee_type)) = 'user' \
           AND (lower(btrim(grantee_id)) = lower(btrim($2)) \
                OR lower(btrim(grantee_id)) = lower(btrim($3))) \
         LIMIT 1",
    )
    .bind::<Text, _>(note_id)
    .bind::<Text, _>(&who.email)
    .bind::<Text, _>(&who.uuid)
    .load::<RoleRow>(conn)
    .ok()
    .and_then(|mut rows| rows.pop())
    .map(|row| row.role.trim().to_ascii_lowercase())
}

fn is_owner(note_owner: &str, who: &Caller) -> bool {
    note_owner.eq_ignore_ascii_case(&who.key)
        || (!who.email.is_empty() && note_owner.eq_ignore_ascii_case(&who.email))
        || (!who.uuid.is_empty() && note_owner.eq_ignore_ascii_case(&who.uuid))
}

/// `app_notes.id` is a uuid column: every path-parameter lookup must bind a
/// real uuid or PostgreSQL answers "operator does not exist: uuid = text".
fn note_uuid(note_id: &str) -> Result<Uuid, NoteError> {
    Uuid::parse_str(note_id).map_err(|_| {
        (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Note not found", "code": "notes_not_found" })),
        )
    })
}

/// `GET /api/notes` — the caller's notes plus every note shared with them.
pub async fn list_notes(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<Value>, NoteError> {
    let who = caller(&user).ok_or_else(unauthorized)?;
    let mut conn = state.conn.get().map_err(db_error)?;
    let rows = diesel::sql_query(
        "SELECT n.id::text AS id, n.owner_id, n.body, n.color, n.pos_x, n.pos_y, \
                (extract(epoch FROM n.created_at) * 1000)::double precision AS ts, \
                (lower(n.owner_id) = lower($1) OR lower(n.owner_id) = lower($2)) AS mine, \
                g.role AS role \
         FROM app_notes n \
         LEFT JOIN resource_permissions g \
           ON g.resource_type = 'note' AND g.resource_id = n.id::text \
          AND lower(btrim(g.grantee_type)) = 'user' \
          AND (lower(btrim(g.grantee_id)) = lower(btrim($1)) \
               OR lower(btrim(g.grantee_id)) = lower(btrim($2))) \
         WHERE lower(n.owner_id) = lower($1) OR lower(n.owner_id) = lower($2) \
            OR g.role IS NOT NULL \
         ORDER BY n.updated_at DESC \
         LIMIT 200",
    )
    .bind::<Text, _>(&who.key)
    .bind::<Text, _>(&who.uuid)
    .load::<NoteRow>(&mut conn)
    .map_err(db_error)?;

    let notes: Vec<Value> = rows
        .into_iter()
        .map(|row| {
            let role = row
                .role
                .map(|stored| stored.trim().to_ascii_lowercase())
                .unwrap_or_else(|| "owner".to_string());
            json!({
                "id": row.id,
                "owner_id": row.owner_id,
                "text": row.body,
                "color": row.color,
                "x": row.pos_x,
                "y": row.pos_y,
                "ts": row.ts,
                "mine": row.mine,
                "role": role,
            })
        })
        .collect();

    Ok(Json(json!({ "notes": notes })))
}

#[derive(Debug, Deserialize)]
pub struct CreateNoteBody {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub color: String,
    pub x: Option<i32>,
    pub y: Option<i32>,
}

/// `POST /api/notes` — create a note owned by the caller.
pub async fn create_note(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(body): Json<CreateNoteBody>,
) -> Result<Json<Value>, NoteError> {
    let who = caller(&user).ok_or_else(unauthorized)?;
    let color = if body.color.trim().is_empty() {
        "#fef3c7".to_string()
    } else {
        validate_color(&body.color)?;
        body.color
    };
    let mut conn = state.conn.get().map_err(db_error)?;
    let created = diesel::sql_query(
        "INSERT INTO app_notes (owner_id, owner_name, body, color, pos_x, pos_y) \
         VALUES ($1, $2, $3, $4, $5, $6) \
         RETURNING id::text AS id, (extract(epoch FROM created_at) * 1000)::double precision AS ts",
    )
    .bind::<Text, _>(&who.key)
    .bind::<Text, _>(who.email.clone())
    .bind::<Text, _>(&body.text)
    .bind::<Text, _>(color)
    .bind::<Nullable<Integer>, _>(body.x)
    .bind::<Nullable<Integer>, _>(body.y)
    .load::<CreatedRow>(&mut conn)
    .map_err(db_error)?
    .pop()
    .ok_or_else(|| db_error("insert returned no row"))?;

    Ok(Json(json!({
        "id": created.id,
        "ts": created.ts,
        "text": body.text,
        "role": "owner",
        "mine": true,
    })))
}

#[derive(Debug, Deserialize)]
pub struct UpdateNoteBody {
    pub text: Option<String>,
    pub color: Option<String>,
    pub x: Option<i32>,
    pub y: Option<i32>,
}

/// `PATCH /api/notes/:id` — owner or editor grant only.
pub async fn update_note(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(note_id): Path<String>,
    Json(body): Json<UpdateNoteBody>,
) -> Result<Json<Value>, NoteError> {
    let who = caller(&user).ok_or_else(unauthorized)?;
    let mut conn = state.conn.get().map_err(db_error)?;
    let note_pk = note_uuid(&note_id)?;
    let owner = diesel::sql_query("SELECT owner_id FROM app_notes WHERE id = $1")
        .bind::<diesel::sql_types::Uuid, _>(note_pk)
        .load::<OwnerRow>(&mut conn)
        .map_err(db_error)?
        .pop()
        .ok_or_else(|| {
            (
                StatusCode::NOT_FOUND,
                Json(json!({ "error": "Note not found", "code": "notes_not_found" })),
            )
        })?;
    if !is_owner(&owner.owner_id, &who) {
        let role = grant_role(&mut conn, &note_id, &who);
        if !matches!(role.as_deref(), Some("editor" | "owner")) {
            return Err(forbidden());
        }
    }
    if let Some(color) = &body.color {
        validate_color(color)?;
    }
    diesel::sql_query(
        "UPDATE app_notes SET \
           body = COALESCE($2, body), color = COALESCE($3, color), \
           pos_x = COALESCE($4, pos_x), pos_y = COALESCE($5, pos_y), \
           updated_at = NOW() \
         WHERE id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(note_pk)
    .bind::<Nullable<Text>, _>(body.text)
    .bind::<Nullable<Text>, _>(body.color)
    .bind::<Nullable<Integer>, _>(body.x)
    .bind::<Nullable<Integer>, _>(body.y)
    .execute(&mut conn)
    .map_err(db_error)?;

    Ok(Json(json!({ "ok": true })))
}

/// `DELETE /api/notes/:id` — owner only.
pub async fn delete_note(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(note_id): Path<String>,
) -> Result<Json<Value>, NoteError> {
    let who = caller(&user).ok_or_else(unauthorized)?;
    let mut conn = state.conn.get().map_err(db_error)?;
    let note_pk = note_uuid(&note_id)?;
    let owner = diesel::sql_query("SELECT owner_id FROM app_notes WHERE id = $1")
        .bind::<diesel::sql_types::Uuid, _>(note_pk)
        .load::<OwnerRow>(&mut conn)
        .map_err(db_error)?
        .pop()
        .ok_or_else(|| {
            (
                StatusCode::NOT_FOUND,
                Json(json!({ "error": "Note not found", "code": "notes_not_found" })),
            )
        })?;
    if !is_owner(&owner.owner_id, &who) {
        return Err(forbidden());
    }
    diesel::sql_query("DELETE FROM app_notes WHERE id = $1")
        .bind::<diesel::sql_types::Uuid, _>(note_pk)
        .execute(&mut conn)
        .map_err(db_error)?;
    Ok(Json(json!({ "ok": true })))
}

fn validate_color(color: &str) -> Result<(), NoteError> {
    if color.len() == 7
        && color.starts_with('#')
        && color[1..].bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Ok(());
    }
    Err((
        StatusCode::BAD_REQUEST,
        Json(json!({"code": "notes_invalid_color"})),
    ))
}

pub fn configure_notes_routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/notes", get(list_notes).post(create_note))
        .route(
            "/api/notes/preferences",
            get(preferences::read).post(preferences::write),
        )
        .route("/api/notes/:id", patch(update_note).delete(delete_note))
}
