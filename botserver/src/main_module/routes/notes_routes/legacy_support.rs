//! One-time per-browser legacy localStorage import for Sticky Notes.

use chrono::{TimeZone, Utc};
use diesel::prelude::*;
use diesel::result::QueryResult;
use diesel::sql_types::{Bool, Integer, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use uuid::Uuid;

use super::model::*;

#[derive(Clone, Debug, Deserialize)]
pub struct LegacyNote {
    #[serde(alias = "clientKey")]
    pub client_key: Option<String>,
    #[serde(alias = "legacyKey")]
    pub legacy_key: Option<String>,
    pub ts: Option<f64>,
    pub text: Option<String>,
    pub color: Option<String>,
    pub x: Option<i32>,
    pub y: Option<i32>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct LegacyGroup {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct LegacyGroups {
    #[serde(default)]
    pub groups: Vec<LegacyGroup>,
    #[serde(default)]
    pub members: BTreeMap<String, String>,
    pub selected: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct LegacyReminder {
    #[serde(alias = "dueAtMs")]
    pub due_at_ms: Option<i64>,
    #[serde(alias = "dueAt")]
    pub due_at: Option<String>,
    #[serde(alias = "tzName")]
    pub tz_name: Option<String>,
    pub zone: Option<String>,
    pub status: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct LegacyView {
    pub list: Option<bool>,
    pub hidden: Option<bool>,
    #[serde(alias = "viewMode")]
    pub view_mode: Option<String>,
    #[serde(alias = "selectedGroupId")]
    pub selected_group_id: Option<String>,
    pub selected: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ImportBody {
    #[serde(alias = "clientId")]
    pub client_id: Option<String>,
    #[serde(default)]
    pub notes: Vec<LegacyNote>,
    pub groups: Option<LegacyGroups>,
    #[serde(default)]
    pub reminders: BTreeMap<String, LegacyReminder>,
    #[serde(default)]
    pub pinned: Vec<String>,
    pub view: Option<LegacyView>,
}

pub(super) struct PreparedNote {
    pub(super) client_key: String,
    pub(super) legacy_key: String,
    pub(super) text: String,
    pub(super) color: String,
    pub(super) x: Option<i32>,
    pub(super) y: Option<i32>,
}

pub(super) struct ImportResult {
    pub(super) already_migrated: bool,
    pub(super) notes_imported: usize,
    pub(super) groups_imported: usize,
}

fn legacy_ts(ts: Option<f64>) -> String {
    match ts {
        Some(value) if value.is_finite() && value.fract() == 0.0 => format!("{}", value as i64),
        Some(value) if value.is_finite() => format!("{value}"),
        _ => String::new(),
    }
}

fn derive_client_key(legacy_key: &str) -> String {
    let cleaned: String = legacy_key
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | ':' | '.'))
        .take(110)
        .collect();
    format!("legacy-{cleaned}")
}

pub(super) fn prepare_notes(raw: &[LegacyNote]) -> Result<Vec<PreparedNote>, NoteError> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for note in raw {
        let legacy_key = note
            .legacy_key
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .or_else(|| Some(legacy_ts(note.ts)).filter(|value| !value.is_empty()));
        let Some(legacy_key) = legacy_key else {
            continue;
        };
        let explicit = clean_client_key(note.client_key.as_deref())?;
        let client_key = explicit.unwrap_or_else(|| derive_client_key(&legacy_key));
        if client_key.len() > 128 || !seen.insert(client_key.clone()) {
            continue;
        }
        let color = note
            .color
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or("#fef3c7")
            .to_string();
        out.push(PreparedNote {
            client_key,
            legacy_key,
            text: note.text.clone().unwrap_or_default(),
            color,
            x: note.x,
            y: note.y,
        });
    }
    Ok(out)
}

pub(super) fn resolve_note_id(map: &HashMap<String, Uuid>, raw: &str) -> Option<Uuid> {
    let key = raw.trim();
    if key.is_empty() {
        return None;
    }
    if let Some(found) = map.get(key) {
        return Some(*found);
    }
    let bare = key.strip_prefix("pending-").unwrap_or(key);
    map.get(bare)
        .or_else(|| map.get(&format!("pending-{bare}")))
        .copied()
}

pub(super) fn insert_legacy_note(
    conn: &mut PgConnection,
    who: &Caller,
    note: &PreparedNote,
) -> QueryResult<(Uuid, bool)> {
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
    .bind::<Text, _>(&note.text)
    .bind::<Text, _>(&note.color)
    .bind::<Nullable<Integer>, _>(note.x)
    .bind::<Nullable<Integer>, _>(note.y)
    .bind::<Text, _>(&note.client_key)
    .bind::<SqlUuid, _>(who.user_id)
    .bind::<SqlUuid, _>(who.org_id)
    .bind::<SqlUuid, _>(who.branch_id)
    .load::<IdRow>(conn)?;
    if let Some(row) = inserted.into_iter().next() {
        if let Ok(id) = Uuid::parse_str(&row.id) {
            return Ok((id, true));
        }
    }
    let existing = diesel::sql_query(
        "SELECT id::text AS id FROM app_notes \
         WHERE owner_user_id = $1 AND org_id = $2 AND branch_id = $3 AND client_key = $4 LIMIT 1",
    )
    .bind::<SqlUuid, _>(who.user_id)
    .bind::<SqlUuid, _>(who.org_id)
    .bind::<SqlUuid, _>(who.branch_id)
    .bind::<Text, _>(&note.client_key)
    .load::<IdRow>(conn)?;
    let id = existing
        .into_iter()
        .next()
        .and_then(|row| Uuid::parse_str(&row.id).ok())
        .ok_or(diesel::result::Error::NotFound)?;
    Ok((id, false))
}

pub(super) fn ensure_group(conn: &mut PgConnection, who: &Caller, name: &str) -> QueryResult<(Uuid, bool)> {
    let existing = diesel::sql_query(
        "SELECT id::text AS id FROM app_note_groups \
         WHERE owner_user_id = $1 AND org_id = $2 AND branch_id = $3 AND lower(name) = lower($4) LIMIT 1",
    )
    .bind::<SqlUuid, _>(who.user_id)
    .bind::<SqlUuid, _>(who.org_id)
    .bind::<SqlUuid, _>(who.branch_id)
    .bind::<Text, _>(name)
    .load::<IdRow>(conn)?;
    if let Some(row) = existing.into_iter().next() {
        if let Ok(id) = Uuid::parse_str(&row.id) {
            return Ok((id, false));
        }
    }
    let inserted = diesel::sql_query(
        "INSERT INTO app_note_groups (owner_id, name, owner_user_id, org_id, branch_id) \
         VALUES ($1, $2, $3, $4, $5) \
         RETURNING id::text AS id",
    )
    .bind::<Text, _>(&who.scope_key)
    .bind::<Text, _>(name)
    .bind::<SqlUuid, _>(who.user_id)
    .bind::<SqlUuid, _>(who.org_id)
    .bind::<SqlUuid, _>(who.branch_id)
    .load::<IdRow>(conn)?;
    let id = inserted
        .into_iter()
        .next()
        .and_then(|row| Uuid::parse_str(&row.id).ok())
        .ok_or(diesel::result::Error::NotFound)?;
    Ok((id, true))
}

pub(super) fn upsert_group_pref(
    conn: &mut PgConnection,
    who: &Caller,
    note_id: Uuid,
    group_id: Option<Uuid>,
) -> QueryResult<()> {
    diesel::sql_query(
        "INSERT INTO app_note_preferences (owner_id, note_id, group_id, owner_user_id, org_id, branch_id, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, NOW()) \
         ON CONFLICT (owner_id, note_id) DO UPDATE SET \
            group_id = EXCLUDED.group_id, owner_user_id = EXCLUDED.owner_user_id, \
            org_id = EXCLUDED.org_id, branch_id = EXCLUDED.branch_id, updated_at = NOW()",
    )
    .bind::<Text, _>(&who.scope_key)
    .bind::<SqlUuid, _>(note_id)
    .bind::<Nullable<SqlUuid>, _>(group_id)
    .bind::<SqlUuid, _>(who.user_id)
    .bind::<SqlUuid, _>(who.org_id)
    .bind::<SqlUuid, _>(who.branch_id)
    .execute(conn)?;
    Ok(())
}

pub(super) fn upsert_reminder_pref(
    conn: &mut PgConnection,
    who: &Caller,
    note_id: Uuid,
    due: Option<chrono::DateTime<Utc>>,
    zone: Option<&str>,
    state: Option<&str>,
) -> QueryResult<()> {
    diesel::sql_query(
        "INSERT INTO app_note_preferences \
            (owner_id, note_id, reminder_at, reminder_zone, reminder_state, owner_user_id, org_id, branch_id, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, NOW()) \
         ON CONFLICT (owner_id, note_id) DO UPDATE SET \
            reminder_at = EXCLUDED.reminder_at, \
            reminder_zone = EXCLUDED.reminder_zone, \
            reminder_state = EXCLUDED.reminder_state, owner_user_id = EXCLUDED.owner_user_id, \
            org_id = EXCLUDED.org_id, branch_id = EXCLUDED.branch_id, updated_at = NOW()",
    )
    .bind::<Text, _>(&who.scope_key)
    .bind::<SqlUuid, _>(note_id)
    .bind::<Nullable<Timestamptz>, _>(due)
    .bind::<Nullable<Text>, _>(zone)
    .bind::<Nullable<Text>, _>(state)
    .bind::<SqlUuid, _>(who.user_id)
    .bind::<SqlUuid, _>(who.org_id)
    .bind::<SqlUuid, _>(who.branch_id)
    .execute(conn)?;
    Ok(())
}

pub(super) fn upsert_pin_pref(conn: &mut PgConnection, who: &Caller, note_id: Uuid) -> QueryResult<()> {
    diesel::sql_query(
        "INSERT INTO app_note_preferences (owner_id, note_id, pinned, owner_user_id, org_id, branch_id, updated_at) \
         VALUES ($1, $2, TRUE, $3, $4, $5, NOW()) \
         ON CONFLICT (owner_id, note_id) DO UPDATE SET pinned = TRUE, \
            owner_user_id = EXCLUDED.owner_user_id, org_id = EXCLUDED.org_id, \
            branch_id = EXCLUDED.branch_id, updated_at = NOW()",
    )
    .bind::<Text, _>(&who.scope_key)
    .bind::<SqlUuid, _>(note_id)
    .bind::<SqlUuid, _>(who.user_id)
    .bind::<SqlUuid, _>(who.org_id)
    .bind::<SqlUuid, _>(who.branch_id)
    .execute(conn)?;
    Ok(())
}

pub(super) fn upsert_view_prefs(
    conn: &mut PgConnection,
    who: &Caller,
    view_mode: &str,
    hidden: bool,
    selected: &str,
) -> QueryResult<()> {
    diesel::sql_query(
        "INSERT INTO app_note_user_prefs \
            (owner_id, view_mode, hidden, selected_group_id, owner_user_id, org_id, branch_id, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, NOW()) \
         ON CONFLICT (owner_id) DO UPDATE SET \
            view_mode = EXCLUDED.view_mode, hidden = EXCLUDED.hidden, \
            selected_group_id = EXCLUDED.selected_group_id, \
            owner_user_id = EXCLUDED.owner_user_id, org_id = EXCLUDED.org_id, branch_id = EXCLUDED.branch_id, \
            version = app_note_user_prefs.version + 1, updated_at = NOW()",
    )
    .bind::<Text, _>(&who.scope_key)
    .bind::<Text, _>(view_mode)
    .bind::<Bool, _>(hidden)
    .bind::<Text, _>(selected)
    .bind::<SqlUuid, _>(who.user_id)
    .bind::<SqlUuid, _>(who.org_id)
    .bind::<SqlUuid, _>(who.branch_id)
    .execute(conn)?;
    Ok(())
}

