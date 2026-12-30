//! One-time per-browser legacy localStorage import endpoint.

use axum::{
    extract::State, response::Json, Extension,
};
use axum::http::HeaderMap;
use chrono::{TimeZone, Utc};
use diesel::connection::Connection;
use diesel::RunQueryDsl;
use diesel::sql_types::{Integer, Text};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

use botcore::shared::state::AppState;
use crate::security::auth::AuthenticatedUser;

use super::legacy_support::{
    ensure_group, insert_legacy_note, prepare_notes, resolve_note_id, upsert_group_pref,
    upsert_pin_pref, upsert_reminder_pref, upsert_view_prefs, ImportResult,
};
use super::model::*;

pub(crate) use super::legacy_support::{ImportBody, LegacyReminder};

/// `POST /api/notes/import` — merge legacy browser state once per browser id.
pub async fn import_legacy(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Json(body): Json<ImportBody>,
) -> Result<Json<Value>, NoteError> {
    let client_id = clean_client_key(body.client_id.as_deref())?.ok_or_else(|| {
        bad_request("notes_invalid_client_id", "A browser client id is required")
    })?;
    let notes = prepare_notes(&body.notes)?;
    let mut groups_prepared: Vec<(String, String)> = Vec::new();
    if let Some(groups) = &body.groups {
        for group in &groups.groups {
            let id = group.id.trim();
            if id.is_empty() || id.len() > 128 {
                continue;
            }
            if let Ok(name) = clean_group_name(&group.name) {
                groups_prepared.push((id.to_string(), name));
            }
        }
    }
    let mut conn = state.conn.get().map_err(db_error)?;
    let who = caller(&user, &headers, &mut conn)?;
    let owner_key = who.scope_key.clone();
    let client_key = client_id.clone();
    let groups_body = body.groups.clone();
    let reminders = body.reminders.clone();
    let pinned = body.pinned.clone();
    let view = body.view.clone();

    let outcome = conn
        .transaction::<ImportResult, diesel::result::Error, _>(|conn| {
            let marker = diesel::sql_query(
                "INSERT INTO app_note_migrations (owner_id, client_id, owner_user_id, org_id, branch_id) \
                 VALUES ($1, $2, $3, $4, $5) ON CONFLICT (owner_id, client_id) DO NOTHING \
                 RETURNING owner_id",
            )
            .bind::<Text, _>(&owner_key)
            .bind::<Text, _>(&client_key)
            .bind::<diesel::sql_types::Uuid, _>(who.user_id)
            .bind::<diesel::sql_types::Uuid, _>(who.org_id)
            .bind::<diesel::sql_types::Uuid, _>(who.branch_id)
            .load::<OwnerRow>(conn)?;
            if marker.is_empty() {
                return Ok(ImportResult {
                    already_migrated: true,
                    notes_imported: 0,
                    groups_imported: 0,
                });
            }
            let mut note_map: HashMap<String, Uuid> = HashMap::new();
            let mut notes_imported = 0usize;
            for note in &notes {
                let (id, created) = insert_legacy_note(conn, &who, note)?;
                if created {
                    notes_imported += 1;
                }
                note_map.insert(note.legacy_key.clone(), id);
                note_map.insert(note.client_key.clone(), id);
            }
            let mut group_map: HashMap<String, Uuid> = HashMap::new();
            let mut groups_imported = 0usize;
            for (legacy_id, name) in &groups_prepared {
                let (id, created) = ensure_group(conn, &who, name)?;
                if created {
                    groups_imported += 1;
                }
                group_map.insert(legacy_id.clone(), id);
            }
            if let Some(groups) = &groups_body {
                for (note_key, legacy_group) in &groups.members {
                    let Some(note_id) = resolve_note_id(&note_map, note_key) else {
                        continue;
                    };
                    let group_id = group_map.get(legacy_group.trim()).copied();
                    if group_id.is_some() {
                        upsert_group_pref(conn, &who, note_id, group_id)?;
                    }
                }
            }
            for (note_key, reminder) in &reminders {
                let Some(note_id) = resolve_note_id(&note_map, note_key) else {
                    continue;
                };
                let due = reminder
                    .due_at_ms
                    .filter(|value| *value > 0)
                    .and_then(|ms| Utc.timestamp_millis_opt(ms).single())
                    .or_else(|| reminder.due_at.as_deref().and_then(parse_rfc3339));
                let state_name = match reminder
                    .status
                    .as_deref()
                    .map(|value| value.trim().to_ascii_lowercase())
                    .as_deref()
                {
                    Some("snoozed") => Some("snoozed"),
                    Some("dismissed") => Some("dismissed"),
                    Some("done") => Some("done"),
                    _ => Some("active"),
                };
                let zone = clean_zone(
                    reminder.zone.as_deref().or(reminder.tz_name.as_deref()),
                    "UTC",
                )
                .unwrap_or_else(|_| "UTC".to_string());
                upsert_reminder_pref(
                    conn,
                    &who,
                    note_id,
                    due,
                    Some(&zone),
                    state_name,
                )?;
            }
            for key in &pinned {
                if let Some(note_id) = resolve_note_id(&note_map, key) {
                    upsert_pin_pref(conn, &who, note_id)?;
                }
            }
            if let Some(view) = &view {
                let view_mode = match view.view_mode.as_deref() {
                    Some("list") => "list",
                    Some("board") => "board",
                    _ if view.list.unwrap_or(false) => "list",
                    _ => "board",
                };
                let selected_raw = view
                    .selected_group_id
                    .as_deref()
                    .or(view.selected.as_deref())
                    .unwrap_or("all");
                let selected = if matches!(selected_raw, "all" | "ungrouped") {
                    selected_raw.to_string()
                } else {
                    group_map
                        .get(selected_raw.trim())
                        .map(Uuid::to_string)
                        .unwrap_or_else(|| "all".to_string())
                };
                upsert_view_prefs(
                    conn,
                    &who,
                    view_mode,
                    view.hidden.unwrap_or(false),
                    &selected,
                )?;
            }
            diesel::sql_query(
                "UPDATE app_note_migrations SET notes_imported = $3, \
                    groups_imported = $4 WHERE owner_id = $1 AND client_id = $2",
            )
            .bind::<Text, _>(&owner_key)
            .bind::<Text, _>(&client_key)
            .bind::<Integer, _>(notes_imported as i32)
            .bind::<Integer, _>(groups_imported as i32)
            .execute(conn)?;
            Ok(ImportResult {
                already_migrated: false,
                notes_imported,
                groups_imported,
            })
        })
        .map_err(db_error)?;
    log::info!(
        "notes: legacy import client={} already_migrated={} notes={} groups={} (personal view prefs last-write-wins)",
        client_id,
        outcome.already_migrated,
        outcome.notes_imported,
        outcome.groups_imported
    );
    Ok(Json(json!({
        "ok": true,
        "already_migrated": outcome.already_migrated,
        "notes_imported": outcome.notes_imported,
        "groups_imported": outcome.groups_imported,
    })))
}
