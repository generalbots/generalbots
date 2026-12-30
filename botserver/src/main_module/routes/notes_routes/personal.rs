//! Per-user note state: reminders, pins and group assignment.

use axum::{
    extract::{Path, State},
    http::HeaderMap,
    response::Json,
    Extension,
};
use chrono::{DateTime, Duration, TimeZone, Utc};
use diesel::prelude::*;
use diesel::sql_types::{
    Bool, Nullable, Text, Timestamptz, Uuid as SqlUuid,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

use botcore::shared::state::AppState;
use crate::security::auth::AuthenticatedUser;

use super::access::*;
use super::model::*;

#[derive(QueryableByName)]
struct CurrentReminderRow {
    #[diesel(sql_type = Nullable<Timestamptz>)]
    reminder_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Text>)]
    reminder_zone: Option<String>,
}

#[derive(QueryableByName)]
struct CurrentPinRow {
    #[diesel(sql_type = Bool)]
    pinned: bool,
}

#[derive(QueryableByName)]
struct ReminderListRow {
    #[diesel(sql_type = Text)]
    note_id: String,
    #[diesel(sql_type = Timestamptz)]
    reminder_at: DateTime<Utc>,
    #[diesel(sql_type = Nullable<Text>)]
    reminder_zone: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    reminder_state: Option<String>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    reminder_snoozed_from: Option<DateTime<Utc>>,
    #[diesel(sql_type = Timestamptz)]
    updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct ReminderBody {
    pub action: Option<String>,
    pub at: Option<String>,
    pub due_at_ms: Option<i64>,
    pub zone: Option<String>,
    pub tz_name: Option<String>,
    pub minutes: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct PinBody {
    pub pinned: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct AssignGroupBody {
    pub group_id: Option<String>,
}

fn reminder_error(message: &str) -> NoteError {
    bad_request("notes_invalid_reminder", message)
}

fn parse_due(body: &ReminderBody) -> Result<DateTime<Utc>, NoteError> {
    if let Some(raw) = body.at.as_deref() {
        if let Some(parsed) = parse_rfc3339(raw) {
            return Ok(parsed);
        }
        return Err(reminder_error("Reminder time must be an ISO-8601 timestamp"));
    }
    if let Some(ms) = body.due_at_ms {
        if ms > 0 {
            if let Some(parsed) = Utc.timestamp_millis_opt(ms).single() {
                return Ok(parsed);
            }
        }
    }
    Err(reminder_error("Reminder time must be an ISO-8601 timestamp"))
}

fn zone_field<'a>(body: &'a ReminderBody) -> Option<&'a str> {
    body.zone.as_deref().or(body.tz_name.as_deref())
}

/// `POST`/`PATCH` `/api/notes/:id/reminder` — set/update/snooze/dismiss/clear/recover.
pub async fn update_reminder(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(note_id): Path<String>,
    Json(body): Json<ReminderBody>,
) -> Result<Json<Value>, NoteError> {
    let note_pk = note_uuid(&note_id)?;
    let mut conn = state.conn.get().map_err(db_error)?;
    let who = caller(&user, &headers, &mut conn)?;
    let meta = require_meta(&mut conn, note_pk, &who)?;
    require_write(&mut conn, &meta, &who)?;

    let action = body
        .action
        .as_deref()
        .map(|value| value.trim().to_ascii_lowercase())
        .or_else(|| body.at.as_ref().map(|_| "set".to_string()))
        .or_else(|| body.due_at_ms.map(|_| "set".to_string()))
        .unwrap_or_else(|| "set".to_string());

    let current = diesel::sql_query(
        "SELECT reminder_at, reminder_zone FROM app_note_preferences \
         WHERE owner_user_id = $1 AND org_id = $2 AND branch_id = $3 AND note_id = $4",
    )
    .bind::<SqlUuid, _>(who.user_id)
    .bind::<SqlUuid, _>(who.org_id)
    .bind::<SqlUuid, _>(who.branch_id)
    .bind::<SqlUuid, _>(note_pk)
    .load::<CurrentReminderRow>(&mut conn)
    .map_err(db_error)?
    .into_iter()
    .next();
    let (previous_at, previous_zone) = match current {
        Some(row) => (row.reminder_at, row.reminder_zone),
        None => (None, None),
    };

    let (reminder_at, reminder_zone, state_name, snoozed_from): (
        Option<DateTime<Utc>>,
        Option<String>,
        Option<String>,
        Option<DateTime<Utc>>,
    ) = match action.as_str() {
        "set" | "update" => {
            let due = parse_due(&body)?;
            let zone = clean_zone(zone_field(&body), "UTC")?;
            (Some(due), Some(zone), Some("active".to_string()), None)
        }
        "snooze" => {
            let minutes = body.minutes.unwrap_or(10);
            if !(1..=525_600).contains(&minutes) {
                return Err(reminder_error("Snooze minutes must be between 1 and 525600"));
            }
            let due = Utc::now() + Duration::minutes(minutes);
            let zone = match zone_field(&body) {
                Some(raw) => clean_zone(Some(raw), "UTC")?,
                None => clean_zone(previous_zone.as_deref(), "UTC")?,
            };
            (
                Some(due),
                Some(zone),
                Some("snoozed".to_string()),
                previous_at,
            )
        }
        "dismiss" => (
            previous_at,
            previous_zone,
            Some("dismissed".to_string()),
            None,
        ),
        "recover" | "done" => (
            previous_at,
            previous_zone,
            Some("done".to_string()),
            None,
        ),
        "clear" => (None, None, None, None),
        _ => {
            return Err(bad_request(
                "notes_invalid_reminder_action",
                "Unknown reminder action",
            ))
        }
    };

    diesel::sql_query(
        "INSERT INTO app_note_preferences \
            (owner_id, note_id, reminder_at, reminder_zone, reminder_state, owner_user_id, org_id, branch_id, \
             reminder_snoozed_from, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, NOW()) \
         ON CONFLICT (owner_id, note_id) DO UPDATE SET \
            reminder_at = EXCLUDED.reminder_at, \
            reminder_zone = EXCLUDED.reminder_zone, \
            reminder_state = EXCLUDED.reminder_state, \
            reminder_snoozed_from = EXCLUDED.reminder_snoozed_from, \
            owner_user_id = EXCLUDED.owner_user_id, org_id = EXCLUDED.org_id, branch_id = EXCLUDED.branch_id, \
            updated_at = NOW()",
    )
    .bind::<Text, _>(&who.scope_key)
    .bind::<SqlUuid, _>(note_pk)
    .bind::<Nullable<Timestamptz>, _>(reminder_at)
    .bind::<Nullable<Text>, _>(reminder_zone)
    .bind::<Nullable<Text>, _>(state_name)
    .bind::<SqlUuid, _>(who.user_id)
    .bind::<SqlUuid, _>(who.org_id)
    .bind::<SqlUuid, _>(who.branch_id)
    .bind::<Nullable<Timestamptz>, _>(snoozed_from)
    .execute(&mut conn)
    .map_err(db_error)?;

    let note = load_note_json(&mut conn, note_pk, &who)?;
    Ok(Json(json!({ "ok": true, "note": note })))
}

/// `DELETE /api/notes/:id/reminder` — clear the personal reminder.
pub async fn delete_reminder(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(note_id): Path<String>,
) -> Result<Json<Value>, NoteError> {
    update_reminder(
        State(state),
        Extension(user),
        headers,
        Path(note_id),
        Json(ReminderBody {
            action: Some("clear".to_string()),
            at: None,
            due_at_ms: None,
            zone: None,
            tz_name: None,
            minutes: None,
        }),
    )
    .await
}

/// `GET /api/notes/reminders` — active/snoozed reminders visible to caller.
pub async fn list_reminders(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
) -> Result<Json<Value>, NoteError> {
    let mut conn = state.conn.get().map_err(db_error)?;
    let who = caller(&user, &headers, &mut conn)?;
    let rows = diesel::sql_query(
        "SELECT p.note_id::text AS note_id, p.reminder_at, p.reminder_zone, \
                p.reminder_state, p.reminder_snoozed_from, p.updated_at \
         FROM app_note_preferences p \
         JOIN app_notes n ON n.id = p.note_id \
         WHERE p.owner_user_id = $1 AND p.org_id = $2 AND p.branch_id = $3 \
           AND n.org_id = $2 AND n.branch_id = $3 AND p.reminder_at IS NOT NULL \
           AND p.reminder_state IN ('active', 'snoozed') \
           AND (n.owner_user_id = $1 \
                OR EXISTS (SELECT 1 FROM resource_permissions g \
                    WHERE g.resource_type = 'note' AND g.resource_id = n.id::text \
                      AND lower(btrim(g.grantee_type)) = 'user' \
                      AND (lower(btrim(g.grantee_id)) = lower(btrim($4)) \
                           OR lower(btrim(g.grantee_id)) = lower(btrim($5))) \
                      AND lower(btrim(g.role)) IN ('owner', 'editor'))) \
         ORDER BY p.reminder_at ASC LIMIT 200",
    )
    .bind::<SqlUuid, _>(who.user_id)
    .bind::<SqlUuid, _>(who.org_id)
    .bind::<SqlUuid, _>(who.branch_id)
    .bind::<Text, _>(&who.email)
    .bind::<Text, _>(&who.uuid)
    .load::<ReminderListRow>(&mut conn)
    .map_err(db_error)?;
    let reminders: Vec<Value> = rows
        .into_iter()
        .map(|row| {
            json!({
                "note_id": row.note_id,
                "reminder_at": rfc3339(row.reminder_at),
                "reminder_zone": row.reminder_zone,
                "reminder_state": row.reminder_state,
                "reminder_snoozed_from": row.reminder_snoozed_from.map(rfc3339),
                "updated_at": rfc3339(row.updated_at),
            })
        })
        .collect();
    Ok(Json(json!({ "reminders": reminders })))
}

async fn set_pin_value(
    state: Arc<AppState>,
    user: AuthenticatedUser,
    headers: HeaderMap,
    note_id: String,
    pinned: Option<bool>,
) -> Result<Json<Value>, NoteError> {
    let note_pk = note_uuid(&note_id)?;
    let mut conn = state.conn.get().map_err(db_error)?;
    let who = caller(&user, &headers, &mut conn)?;
    let meta = require_meta(&mut conn, note_pk, &who)?;
    require_write(&mut conn, &meta, &who)?;
    let target = match pinned {
        Some(value) => value,
        None => {
            let current = diesel::sql_query(
                "SELECT pinned FROM app_note_preferences \
                 WHERE owner_user_id = $1 AND org_id = $2 AND branch_id = $3 AND note_id = $4",
            )
            .bind::<SqlUuid, _>(who.user_id)
            .bind::<SqlUuid, _>(who.org_id)
            .bind::<SqlUuid, _>(who.branch_id)
            .bind::<SqlUuid, _>(note_pk)
            .load::<CurrentPinRow>(&mut conn)
            .map_err(db_error)?
            .into_iter()
            .next()
            .map(|row| row.pinned)
            .unwrap_or(false);
            !current
        }
    };
    diesel::sql_query(
        "INSERT INTO app_note_preferences (owner_id, note_id, pinned, owner_user_id, org_id, branch_id, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, NOW()) \
         ON CONFLICT (owner_id, note_id) DO UPDATE SET \
            pinned = EXCLUDED.pinned, owner_user_id = EXCLUDED.owner_user_id, \
            org_id = EXCLUDED.org_id, branch_id = EXCLUDED.branch_id, updated_at = NOW()",
    )
    .bind::<Text, _>(&who.scope_key)
    .bind::<SqlUuid, _>(note_pk)
    .bind::<Bool, _>(target)
    .bind::<SqlUuid, _>(who.user_id)
    .bind::<SqlUuid, _>(who.org_id)
    .bind::<SqlUuid, _>(who.branch_id)
    .execute(&mut conn)
    .map_err(db_error)?;
    let note = load_note_json(&mut conn, note_pk, &who)?;
    Ok(Json(json!({ "ok": true, "pinned": target, "note": note })))
}

/// `POST`/`PATCH` `/api/notes/:id/pin` — set or toggle personal pin.
pub async fn update_pin(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(note_id): Path<String>,
    Json(body): Json<PinBody>,
) -> Result<Json<Value>, NoteError> {
    set_pin_value(state, user, headers, note_id, body.pinned).await
}

/// `DELETE /api/notes/:id/pin` — unpin.
pub async fn delete_pin(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(note_id): Path<String>,
) -> Result<Json<Value>, NoteError> {
    set_pin_value(state, user, headers, note_id, Some(false)).await
}

async fn assign_group_value(
    state: Arc<AppState>,
    user: AuthenticatedUser,
    headers: HeaderMap,
    note_id: String,
    group_id: Option<String>,
) -> Result<Json<Value>, NoteError> {
    let note_pk = note_uuid(&note_id)?;
    let mut conn = state.conn.get().map_err(db_error)?;
    let who = caller(&user, &headers, &mut conn)?;
    let meta = require_meta(&mut conn, note_pk, &who)?;
    require_write(&mut conn, &meta, &who)?;
    let cleaned = group_id
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let group_pk: Option<Uuid> = match cleaned.as_deref() {
        None => None,
        Some(raw) => {
            let parsed = Uuid::parse_str(raw).map_err(|_| {
                bad_request("notes_group_not_found", "Group was not found")
            })?;
            let exists = diesel::sql_query(
                "SELECT id::text AS id FROM app_note_groups WHERE id = $1 \
                 AND owner_user_id = $2 AND org_id = $3 AND branch_id = $4",
            )
            .bind::<SqlUuid, _>(parsed)
            .bind::<SqlUuid, _>(who.user_id)
            .bind::<SqlUuid, _>(who.org_id)
            .bind::<SqlUuid, _>(who.branch_id)
            .load::<IdRow>(&mut conn)
            .map_err(db_error)?;
            if exists.is_empty() {
                return Err(bad_request("notes_group_not_found", "Group was not found"));
            }
            Some(parsed)
        }
    };
    diesel::sql_query(
        "INSERT INTO app_note_preferences (owner_id, note_id, group_id, owner_user_id, org_id, branch_id, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, NOW()) \
         ON CONFLICT (owner_id, note_id) DO UPDATE SET \
            group_id = EXCLUDED.group_id, owner_user_id = EXCLUDED.owner_user_id, \
            org_id = EXCLUDED.org_id, branch_id = EXCLUDED.branch_id, updated_at = NOW()",
    )
    .bind::<Text, _>(&who.scope_key)
    .bind::<SqlUuid, _>(note_pk)
    .bind::<Nullable<SqlUuid>, _>(group_pk)
    .bind::<SqlUuid, _>(who.user_id)
    .bind::<SqlUuid, _>(who.org_id)
    .bind::<SqlUuid, _>(who.branch_id)
    .execute(&mut conn)
    .map_err(db_error)?;
    let note = load_note_json(&mut conn, note_pk, &who)?;
    Ok(Json(json!({ "ok": true, "note": note })))
}

/// `POST`/`PATCH`/`PUT` `/api/notes/:id/group` — assign or clear membership.
pub async fn assign_group(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(note_id): Path<String>,
    Json(body): Json<AssignGroupBody>,
) -> Result<Json<Value>, NoteError> {
    assign_group_value(state, user, headers, note_id, body.group_id).await
}

/// `DELETE /api/notes/:id/group` — move back to Ungrouped.
pub async fn unassign_group(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(note_id): Path<String>,
) -> Result<Json<Value>, NoteError> {
    assign_group_value(state, user, headers, note_id, None).await
}
