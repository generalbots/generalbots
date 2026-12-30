//! Shared row types, response mappers and validation for the notes routes.

use axum::{http::{HeaderMap, StatusCode}, response::Json};
use chrono::{DateTime, SecondsFormat, Utc};
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Bool, Double, Integer, Nullable, Text, Timestamptz};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::security::auth::AuthenticatedUser;

pub(crate) type NoteError = (StatusCode, Json<Value>);

#[derive(QueryableByName)]
pub(crate) struct NoteRow {
    #[diesel(sql_type = Text)]
    pub(crate) id: String,
    #[diesel(sql_type = Text)]
    pub(crate) body: String,
    #[diesel(sql_type = Text)]
    pub(crate) color: String,
    #[diesel(sql_type = Nullable<Integer>)]
    pub(crate) pos_x: Option<i32>,
    #[diesel(sql_type = Nullable<Integer>)]
    pub(crate) pos_y: Option<i32>,
    #[diesel(sql_type = Double)]
    pub(crate) ts: f64,
    #[diesel(sql_type = Bool)]
    pub(crate) mine: bool,
    #[diesel(sql_type = Nullable<Text>)]
    pub(crate) role: Option<String>,
    #[diesel(sql_type = BigInt)]
    pub(crate) version: i64,
    #[diesel(sql_type = Timestamptz)]
    pub(crate) updated_at: DateTime<Utc>,
    #[diesel(sql_type = Nullable<Text>)]
    pub(crate) client_key: Option<String>,
    #[diesel(sql_type = Bool)]
    pub(crate) pinned: bool,
    #[diesel(sql_type = Nullable<Text>)]
    pub(crate) group_id: Option<String>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub(crate) reminder_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Text>)]
    pub(crate) reminder_zone: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    pub(crate) reminder_state: Option<String>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub(crate) reminder_snoozed_from: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub(crate) pref_updated_at: Option<DateTime<Utc>>,
}

#[derive(QueryableByName)]
pub(crate) struct OwnerRow {
    #[diesel(sql_type = Text)]
    pub(crate) owner_id: String,
}

#[derive(QueryableByName)]
pub(crate) struct IdRow {
    #[diesel(sql_type = Text)]
    pub(crate) id: String,
}

#[derive(QueryableByName)]
pub(crate) struct RoleRow {
    #[diesel(sql_type = Text)]
    pub(crate) role: String,
}

#[derive(QueryableByName)]
pub(crate) struct MetaRow {
    #[diesel(sql_type = Text)]
    pub(crate) owner_id: String,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub(crate) org_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub(crate) branch_id: Uuid,
    #[diesel(sql_type = BigInt)]
    pub(crate) version: i64,
    #[diesel(sql_type = Timestamptz)]
    pub(crate) updated_at: DateTime<Utc>,
}

#[derive(QueryableByName)]
pub(crate) struct GroupRow {
    #[diesel(sql_type = Text)]
    pub(crate) id: String,
    #[diesel(sql_type = Text)]
    pub(crate) name: String,
    #[diesel(sql_type = BigInt)]
    pub(crate) version: i64,
    #[diesel(sql_type = Timestamptz)]
    pub(crate) updated_at: DateTime<Utc>,
}

#[derive(QueryableByName)]
pub(crate) struct PrefsRow {
    #[diesel(sql_type = Text)]
    pub(crate) view_mode: String,
    #[diesel(sql_type = Bool)]
    pub(crate) hidden: bool,
    #[diesel(sql_type = Text)]
    pub(crate) selected_group_id: String,
    #[diesel(sql_type = BigInt)]
    pub(crate) version: i64,
    #[diesel(sql_type = Timestamptz)]
    pub(crate) updated_at: DateTime<Utc>,
}

#[derive(QueryableByName)]
pub(crate) struct TimestampRow {
    #[diesel(sql_type = Timestamptz)]
    pub(crate) updated_at: DateTime<Utc>,
}

pub(crate) struct Caller {
    pub(crate) user_id: Uuid,
    pub(crate) org_id: Uuid,
    pub(crate) branch_id: Uuid,
    pub(crate) key: String,
    pub(crate) scope_key: String,
    pub(crate) email: String,
    pub(crate) uuid: String,
}

#[derive(QueryableByName)]
struct BranchScopeRow {
    #[diesel(sql_type = Bool)]
    allowed: bool,
}

pub(crate) fn caller(
    user: &AuthenticatedUser,
    headers: &HeaderMap,
    conn: &mut PgConnection,
) -> Result<Caller, NoteError> {
    let email = user.email.clone().unwrap_or_default();
    let uuid = if user.user_id.is_nil() {
        String::new()
    } else {
        user.user_id.to_string()
    };
    if uuid.is_empty() && (email.trim().is_empty() || email == "session-user") {
        return Err(unauthorized());
    }
    let user_id = Uuid::parse_str(&uuid).map_err(|_| unauthorized())?;
    if let Some(subject) = botsecurity_core::tenant::user_id_from_request(headers) {
        let request_user_id = Uuid::parse_str(subject.trim()).map_err(|_| unauthorized())?;
        if request_user_id != user_id {
            return Err(forbidden());
        }
    }
    let org_id = botsecurity_core::tenant::org_from_request(headers)
        .filter(|id| !id.is_nil())
        .ok_or_else(scope_unavailable)?;
    if user.organization_id.is_some_and(|auth_org| !auth_org.is_nil() && auth_org != org_id) {
        return Err(forbidden());
    }
    let branch_id = botsecurity_core::tenant::branch_from_request(headers, conn)
        .filter(|id| !id.is_nil())
        .ok_or_else(scope_unavailable)?;
    let branch_scope = diesel::sql_query(
        "SELECT EXISTS (SELECT 1 FROM branches WHERE id = $1 AND org_id = $2 AND is_active = TRUE) AS allowed",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Uuid, _>(org_id)
    .get_result::<BranchScopeRow>(conn)
    .map_err(db_error)?;
    if !branch_scope.allowed {
        return Err(forbidden());
    }
    let key = if email.trim().is_empty() || email == "session-user" {
        uuid.clone()
    } else {
        email.clone()
    };
    let scope_key = format!("{}:{}:{}", user_id, org_id, branch_id);
    Ok(Caller { user_id, org_id, branch_id, key, scope_key, email, uuid })
}

pub(crate) fn unauthorized() -> NoteError {
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({ "error": "Authentication required", "code": "notes_unauthenticated" })),
    )
}

pub(crate) fn db_error(e: impl std::fmt::Display) -> NoteError {
    botlog::safe_error!("notes: database error: {e}");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({ "error": "Could not complete the notes request", "code": "notes_storage_error" })),
    )
}

pub(crate) fn forbidden() -> NoteError {
    (
        StatusCode::FORBIDDEN,
        Json(json!({
            "error": "This note does not allow this action",
            "code": "notes_acl_denied",
            "reason": "insufficient-role",
        })),
    )
}

pub(crate) fn scope_unavailable() -> NoteError {
    (
        StatusCode::FORBIDDEN,
        Json(json!({
            "error": "A verified organization and branch are required",
            "code": "notes_scope_unavailable",
        })),
    )
}

pub(crate) fn not_found() -> NoteError {
    (
        StatusCode::NOT_FOUND,
        Json(json!({ "error": "Note not found", "code": "notes_not_found" })),
    )
}

pub(crate) fn bad_request(code: &str, message: &str) -> NoteError {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({ "error": message, "code": code })),
    )
}

pub(crate) fn conflict(code: &str, message: &str, current: Value) -> NoteError {
    (
        StatusCode::CONFLICT,
        Json(json!({ "error": message, "code": code, "current": current })),
    )
}

/// `app_notes.id` is a uuid column: every path-parameter lookup must bind a
/// real uuid or PostgreSQL answers "operator does not exist: uuid = text".
pub(crate) fn note_uuid(note_id: &str) -> Result<Uuid, NoteError> {
    Uuid::parse_str(note_id).map_err(|_| not_found())
}

pub(crate) fn rfc3339(value: DateTime<Utc>) -> String {
    value.to_rfc3339_opts(SecondsFormat::Micros, true)
}

pub(crate) fn parse_rfc3339(raw: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw.trim())
        .ok()
        .map(|value| value.with_timezone(&Utc))
}

/// Legacy/client idempotency keys are opaque but bounded and printable.
pub(crate) fn clean_client_key(raw: Option<&str>) -> Result<Option<String>, NoteError> {
    let Some(text) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    if text.len() > 128
        || !text
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | ':' | '.'))
    {
        return Err(bad_request(
            "notes_invalid_client_key",
            "Invalid note client key",
        ));
    }
    Ok(Some(text.to_string()))
}

/// IANA zone names are validated syntactically: letters, digits, `_`, `-`,
/// `+`, `/` and `.` with bounded length (for example `America/Sao_Paulo`).
pub(crate) fn clean_zone(raw: Option<&str>, fallback: &str) -> Result<String, NoteError> {
    let text = raw.map(str::trim).filter(|value| !value.is_empty()).unwrap_or(fallback);
    if text.is_empty()
        || text.len() > 64
        || text.starts_with('/')
        || text.ends_with('/')
        || text.contains("..")
        || !text.chars().all(|ch| {
            ch.is_ascii_alphanumeric() || matches!(ch, '/' | '_' | '-' | '+' | '.')
        })
    {
        return Err(bad_request(
            "notes_invalid_zone",
            "Reminder timezone must be a valid IANA zone",
        ));
    }
    Ok(text.to_string())
}

pub(crate) fn clean_group_name(raw: &str) -> Result<String, NoteError> {
    let name = raw.trim();
    if name.is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
        return Err(bad_request(
            "notes_invalid_group_name",
            "Group names must be 1 to 40 characters",
        ));
    }
    Ok(name.to_string())
}

pub(crate) fn note_json(row: NoteRow) -> Value {
    let role = row
        .role
        .map(|stored| stored.trim().to_ascii_lowercase())
        .unwrap_or_else(|| "owner".to_string());
    let mine = row.mine || role == "owner";
    json!({
        "id": row.id,
        "text": row.body,
        "color": row.color,
        "x": row.pos_x,
        "y": row.pos_y,
        "ts": row.ts,
        "mine": mine,
        "role": role,
        "version": row.version,
        "updated_at": rfc3339(row.updated_at),
        "client_key": row.client_key,
        "pinned": row.pinned,
        "group_id": row.group_id,
        "reminder_at": row.reminder_at.map(rfc3339),
        "reminder_zone": row.reminder_zone,
        "reminder_state": row.reminder_state,
        "reminder_snoozed_from": row.reminder_snoozed_from.map(rfc3339),
        "preferences_updated_at": row.pref_updated_at.map(rfc3339),
    })
}

pub(crate) fn group_json(row: GroupRow) -> Value {
    json!({
        "id": row.id,
        "name": row.name,
        "version": row.version,
        "updated_at": rfc3339(row.updated_at),
    })
}

pub(crate) fn prefs_json(row: PrefsRow) -> Value {
    json!({
        "view_mode": row.view_mode,
        "hidden": row.hidden,
        "selected_group_id": row.selected_group_id,
        "version": row.version,
        "updated_at": rfc3339(row.updated_at),
    })
}

pub(crate) fn edit_denied(role: Option<&str>) -> bool {
    !matches!(role, Some("owner" | "editor"))
}
