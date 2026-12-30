//! Sticky notes (#3038, #4660).
//!
//! PostgreSQL is the source of truth for note content (shared through
//! `resource_permissions` with `resource_type = "note"`), per-user groups,
//! reminders, pins and board view preferences. A viewer/commenter can read a
//! shared note; only the owner or an editor can change content or personal
//! note state, and only the owner can delete. Updates carry an optimistic
//! version/updated_at token and stale writes return `409` with the current row.
//!
//! Raw SQL keeps this module independent of the Diesel schema crate; tables
//! are created by migrations `6.9.7-app-notes` and `7.0.3-app-notes-state`.

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::Json,
    routing::{get, patch, post},
    Extension, Router,
};
use diesel::prelude::*;
use diesel::sql_types::{Integer, Nullable, Text, Timestamptz};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

use crate::security::auth::AuthenticatedUser;
use botcore::shared::state::AppState;

mod access;
mod groups;
mod legacy;
mod legacy_support;
mod model;
mod personal;
#[cfg(test)]
mod tests;

use access::*;
use model::*;

/// `GET /api/notes` — caller notes, shared notes plus personal state.
pub async fn list_notes(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
) -> Result<Json<Value>, NoteError> {
    let mut conn = state.conn.get().map_err(db_error)?;
    let who = caller(&user, &headers, &mut conn)?;
    Ok(Json(notes_payload(&mut conn, &who)?))
}

#[derive(Debug, Deserialize)]
pub struct CreateNoteBody {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub color: String,
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub client_key: Option<String>,
}

/// `POST /api/notes` — create a note owned by the caller.
pub async fn create_note(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Json(body): Json<CreateNoteBody>,
) -> Result<Json<Value>, NoteError> {
    let client_key = clean_client_key(body.client_key.as_deref())?;
    let color = if body.color.trim().is_empty() {
        "#fef3c7".to_string()
    } else {
        body.color.trim().to_string()
    };
    let mut conn = state.conn.get().map_err(db_error)?;
    let who = caller(&user, &headers, &mut conn)?;
    let inserted = diesel::sql_query(
        "INSERT INTO app_notes \
            (owner_id, owner_name, body, color, pos_x, pos_y, client_key, owner_user_id, org_id, branch_id) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) \
         ON CONFLICT (owner_user_id, org_id, branch_id, client_key) \
             WHERE owner_user_id IS NOT NULL AND org_id IS NOT NULL AND branch_id IS NOT NULL AND client_key IS NOT NULL \
         DO NOTHING RETURNING id::text AS id",
    )
    .bind::<Text, _>(&who.key)
    .bind::<Text, _>(&who.email)
    .bind::<Text, _>(&body.text)
    .bind::<Text, _>(&color)
    .bind::<Nullable<Integer>, _>(body.x)
    .bind::<Nullable<Integer>, _>(body.y)
    .bind::<Nullable<Text>, _>(client_key.clone())
    .bind::<diesel::sql_types::Uuid, _>(who.user_id)
    .bind::<diesel::sql_types::Uuid, _>(who.org_id)
    .bind::<diesel::sql_types::Uuid, _>(who.branch_id)
    .load::<IdRow>(&mut conn)
    .map_err(db_error)?;

    let (note_pk, deduplicated) = match inserted.into_iter().next() {
        Some(row) => (Uuid::parse_str(&row.id).map_err(db_error)?, false),
        None => {
            let existing_key = client_key.clone().ok_or_else(|| db_error("insert returned no row"))?;
            let existing = diesel::sql_query(
                "SELECT id::text AS id FROM app_notes \
                 WHERE owner_user_id = $1 AND org_id = $2 AND branch_id = $3 AND client_key = $4 LIMIT 1",
            )
            .bind::<diesel::sql_types::Uuid, _>(who.user_id)
            .bind::<diesel::sql_types::Uuid, _>(who.org_id)
            .bind::<diesel::sql_types::Uuid, _>(who.branch_id)
            .bind::<Text, _>(&existing_key)
            .load::<IdRow>(&mut conn)
            .map_err(db_error)?;
            let row = existing.into_iter().next().ok_or_else(|| db_error("duplicate note missing"))?;
            (Uuid::parse_str(&row.id).map_err(db_error)?, true)
        }
    };
    let mut note = load_note_json(&mut conn, note_pk, &who)?;
    if let Some(object) = note.as_object_mut() {
        object.insert("ok".to_string(), json!(true));
        object.insert("deduplicated".to_string(), json!(deduplicated));
    }
    Ok(Json(note))
}

#[derive(Debug, Deserialize)]
pub struct UpdateNoteBody {
    pub text: Option<String>,
    pub color: Option<String>,
    pub x: Option<i32>,
    pub y: Option<i32>,
    #[serde(alias = "version")]
    pub expected_version: Option<i64>,
    pub expected_updated_at: Option<String>,
}

impl UpdateNoteBody {
    fn has_concurrency_token(&self) -> bool {
        self.expected_version.is_some() || self.expected_updated_at.is_some()
    }
}

fn conflict_current(
    conn: &mut PgConnection,
    note_pk: Uuid,
    who: &Caller,
) -> Result<NoteError, NoteError> {
    let current = load_note_for_caller(conn, note_pk, who)?.unwrap_or(Value::Null);
    Ok(conflict(
        "notes_conflict",
        "Note changed on the server",
        current,
    ))
}

/// `PATCH /api/notes/:id` — owner or editor grant only, versioned.
pub async fn update_note(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(note_id): Path<String>,
    Json(body): Json<UpdateNoteBody>,
) -> Result<Json<Value>, NoteError> {
    let note_pk = note_uuid(&note_id)?;
    if !body.has_concurrency_token() {
        return Err(bad_request(
            "notes_version_required",
            "A note version or expected_updated_at token is required",
        ));
    }
    let mut conn = state.conn.get().map_err(db_error)?;
    let who = caller(&user, &headers, &mut conn)?;
    let meta = require_meta(&mut conn, note_pk, &who)?;
    require_write(&mut conn, &meta, &who)?;

    let expected_at = match body.expected_updated_at.as_deref() {
        Some(raw) => Some(parse_rfc3339(raw).ok_or_else(|| {
            bad_request(
                "notes_invalid_timestamp",
                "expected_updated_at must be an ISO-8601 timestamp",
            )
        })?),
        None => None,
    };
    if let Some(expected) = body.expected_version {
        if expected != meta.version {
            return Err(conflict_current(&mut conn, note_pk, &who)?);
        }
    }
    if let Some(expected) = expected_at.as_ref() {
        if expected != &meta.updated_at {
            return Err(conflict_current(&mut conn, note_pk, &who)?);
        }
    }

    let updated = if let Some(expected) = body.expected_version {
        diesel::sql_query(
            "UPDATE app_notes SET body = COALESCE($2, body), \
                color = COALESCE($3, color), pos_x = COALESCE($4, pos_x), \
                pos_y = COALESCE($5, pos_y), version = version + 1, \
                updated_at = NOW() \
             WHERE id = $1 AND version = $6 RETURNING updated_at",
        )
        .bind::<diesel::sql_types::Uuid, _>(note_pk)
        .bind::<Nullable<Text>, _>(body.text.clone())
        .bind::<Nullable<Text>, _>(body.color.clone())
        .bind::<Nullable<Integer>, _>(body.x)
        .bind::<Nullable<Integer>, _>(body.y)
        .bind::<diesel::sql_types::BigInt, _>(expected)
        .load::<TimestampRow>(&mut conn)
        .map_err(db_error)?
        .into_iter()
        .next()
        .is_some()
    } else if let Some(expected) = expected_at {
        diesel::sql_query(
            "UPDATE app_notes SET body = COALESCE($2, body), \
                color = COALESCE($3, color), pos_x = COALESCE($4, pos_x), \
                pos_y = COALESCE($5, pos_y), version = version + 1, \
                updated_at = NOW() \
             WHERE id = $1 AND updated_at = $6 RETURNING updated_at",
        )
        .bind::<diesel::sql_types::Uuid, _>(note_pk)
        .bind::<Nullable<Text>, _>(body.text.clone())
        .bind::<Nullable<Text>, _>(body.color.clone())
        .bind::<Nullable<Integer>, _>(body.x)
        .bind::<Nullable<Integer>, _>(body.y)
        .bind::<Timestamptz, _>(expected)
        .load::<TimestampRow>(&mut conn)
        .map_err(db_error)?
        .into_iter()
        .next()
        .is_some()
    } else {
        false
    };
    if !updated {
        return Err(conflict_current(&mut conn, note_pk, &who)?);
    }
    let note = load_note_json(&mut conn, note_pk, &who)?;
    let version = note.get("version").cloned().unwrap_or(Value::Null);
    let updated_at = note.get("updated_at").cloned().unwrap_or(Value::Null);
    Ok(Json(json!({
        "ok": true,
        "note": note,
        "version": version,
        "updated_at": updated_at,
    })))
}

/// `DELETE /api/notes/:id` — owner only.
pub async fn delete_note(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(note_id): Path<String>,
) -> Result<Json<Value>, NoteError> {
    let note_pk = note_uuid(&note_id)?;
    let mut conn = state.conn.get().map_err(db_error)?;
    let who = caller(&user, &headers, &mut conn)?;
    let meta = require_meta(&mut conn, note_pk, &who)?;
    if !is_owner(meta.owner_user_id, &who) {
        return Err(forbidden());
    }
    let deleted = conn.transaction::<bool, diesel::result::Error, _>(|conn| {
        let count = diesel::sql_query(
            "DELETE FROM app_notes WHERE id = $1 AND owner_user_id = $2 AND org_id = $3 AND branch_id = $4",
        )
        .bind::<diesel::sql_types::Uuid, _>(note_pk)
        .bind::<diesel::sql_types::Uuid, _>(who.user_id)
        .bind::<diesel::sql_types::Uuid, _>(who.org_id)
        .bind::<diesel::sql_types::Uuid, _>(who.branch_id)
        .execute(conn)?;
        if count > 0 {
            diesel::sql_query(
                "DELETE FROM resource_permissions WHERE resource_type = 'note' AND resource_id = $1",
            )
            .bind::<Text, _>(&note_pk.to_string())
            .execute(conn)?;
        }
        Ok(count > 0)
    })
    .map_err(db_error)?;
    if !deleted {
        return Err(not_found());
    }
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
            "/api/notes/groups",
            get(groups::list_groups_handler).post(groups::create_group),
        )
        .route(
            "/api/notes/groups/:id",
            patch(groups::update_group)
                .put(groups::update_group)
                .delete(groups::delete_group),
        )
        .route(
            "/api/notes/preferences",
            get(groups::get_preferences)
                .patch(groups::update_preferences)
                .put(groups::put_preferences)
                .post(groups::put_preferences),
        )
        .route("/api/notes/reminders", get(personal::list_reminders))
        .route("/api/notes/import", post(legacy::import_legacy))
        .route("/api/notes/migrate", post(legacy::import_legacy))
        .route("/api/notes/:id", patch(update_note).delete(delete_note))
        .route(
            "/api/notes/:id/reminder",
            post(personal::update_reminder)
                .patch(personal::update_reminder)
                .delete(personal::delete_reminder),
        )
        .route(
            "/api/notes/:id/pin",
            post(personal::update_pin)
                .patch(personal::update_pin)
                .put(personal::update_pin)
                .delete(personal::delete_pin),
        )
        .route(
            "/api/notes/:id/group",
            post(personal::assign_group)
                .patch(personal::assign_group)
                .put(personal::assign_group)
                .delete(personal::unassign_group),
        )
}
