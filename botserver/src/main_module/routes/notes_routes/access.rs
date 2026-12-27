//! Access checks and caller-scoped reads for notes, groups and preferences.

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{Text, Uuid as SqlUuid};
use serde_json::{json, Value};
use uuid::Uuid;

use super::model::*;

pub(crate) struct NoteMeta {
    pub(crate) id: Uuid,
    pub(crate) owner_id: String,
    pub(crate) version: i64,
    pub(crate) updated_at: DateTime<Utc>,
}

const NOTE_COLUMNS: &str = "n.id::text AS id, n.owner_id, n.body, n.color, n.pos_x, n.pos_y, \
    (extract(epoch FROM n.created_at) * 1000)::double precision AS ts, \
    (lower(n.owner_id) = lower($1) OR lower(n.owner_id) = lower($2)) AS mine, \
    g.role AS role, n.version, n.updated_at, n.client_key, \
    COALESCE(p.pinned, FALSE) AS pinned, grp.id::text AS group_id, \
    p.reminder_at, p.reminder_zone, p.reminder_state, p.reminder_snoozed_from, \
    p.updated_at AS pref_updated_at";

const NOTE_JOINS: &str = "FROM app_notes n \
    LEFT JOIN LATERAL ( \
        SELECT role FROM resource_permissions \
        WHERE resource_type = 'note' AND resource_id = n.id::text \
          AND lower(btrim(grantee_type)) = 'user' \
          AND (lower(btrim(grantee_id)) = lower(btrim($1)) \
               OR lower(btrim(grantee_id)) = lower(btrim($2))) \
        ORDER BY CASE lower(btrim(role)) WHEN 'owner' THEN 0 ELSE 1 END \
        LIMIT 1 \
    ) g ON TRUE \
    LEFT JOIN app_note_preferences p \
      ON p.note_id = n.id AND p.owner_id = $1 \
    LEFT JOIN app_note_groups grp \
      ON grp.id = p.group_id AND grp.owner_id = $1";

const ACCESS_WHERE: &str = "(lower(n.owner_id) = lower($1) OR lower(n.owner_id) = lower($2) \
    OR g.role IS NOT NULL)";

pub(crate) fn grant_role(conn: &mut PgConnection, note_id: &str, who: &Caller) -> Option<String> {
    diesel::sql_query(
        "SELECT role FROM resource_permissions \
         WHERE resource_type = 'note' AND resource_id = $1 \
           AND lower(btrim(grantee_type)) = 'user' \
           AND (lower(btrim(grantee_id)) = lower(btrim($2)) \
                OR lower(btrim(grantee_id)) = lower(btrim($3))) \
         ORDER BY CASE lower(btrim(role)) WHEN 'owner' THEN 0 ELSE 1 END LIMIT 1",
    )
    .bind::<Text, _>(note_id)
    .bind::<Text, _>(&who.email)
    .bind::<Text, _>(&who.uuid)
    .load::<RoleRow>(conn)
    .ok()
    .and_then(|mut rows| rows.pop())
    .map(|row| row.role.trim().to_ascii_lowercase())
}

pub(crate) fn is_owner(note_owner: &str, who: &Caller) -> bool {
    note_owner.eq_ignore_ascii_case(&who.key)
        || (!who.email.is_empty() && note_owner.eq_ignore_ascii_case(&who.email))
        || (!who.uuid.is_empty() && note_owner.eq_ignore_ascii_case(&who.uuid))
}

pub(crate) fn load_note_meta(
    conn: &mut PgConnection,
    note_pk: Uuid,
) -> Result<Option<NoteMeta>, NoteError> {
    let rows = diesel::sql_query(
        "SELECT owner_id, version, updated_at FROM app_notes WHERE id = $1",
    )
    .bind::<SqlUuid, _>(note_pk)
    .load::<MetaRow>(conn)
    .map_err(db_error)?;
    Ok(rows.into_iter().next().map(|row| NoteMeta {
        id: note_pk,
        owner_id: row.owner_id,
        version: row.version,
        updated_at: row.updated_at,
    }))
}

pub(crate) fn require_meta(
    conn: &mut PgConnection,
    note_pk: Uuid,
) -> Result<NoteMeta, NoteError> {
    load_note_meta(conn, note_pk)?.ok_or_else(not_found)
}

pub(crate) fn effective_role(
    conn: &mut PgConnection,
    meta: &NoteMeta,
    who: &Caller,
) -> Option<String> {
    if is_owner(&meta.owner_id, who) {
        return Some("owner".to_string());
    }
    grant_role(conn, &meta.id.to_string(), who)
}

/// Content edits, reminders, pins and group membership require owner/editor.
pub(crate) fn require_write(
    conn: &mut PgConnection,
    meta: &NoteMeta,
    who: &Caller,
) -> Result<(), NoteError> {
    let role = effective_role(conn, meta, who);
    if edit_denied(role.as_deref()) {
        return Err(forbidden());
    }
    Ok(())
}

pub(crate) fn load_note_for_caller(
    conn: &mut PgConnection,
    note_pk: Uuid,
    who: &Caller,
) -> Result<Option<Value>, NoteError> {
    let sql = format!(
        "SELECT {NOTE_COLUMNS} {NOTE_JOINS} \
         WHERE {ACCESS_WHERE} AND n.id = $3 LIMIT 1"
    );
    let rows = diesel::sql_query(sql.as_str())
        .bind::<Text, _>(&who.key)
        .bind::<Text, _>(&who.uuid)
        .bind::<SqlUuid, _>(note_pk)
        .load::<NoteRow>(conn)
        .map_err(db_error)?;
    Ok(rows.into_iter().next().map(note_json))
}

pub(crate) fn load_note_json(
    conn: &mut PgConnection,
    note_pk: Uuid,
    who: &Caller,
) -> Result<Value, NoteError> {
    load_note_for_caller(conn, note_pk, who)?.ok_or_else(not_found)
}

pub(crate) fn list_groups(
    conn: &mut PgConnection,
    owner: &str,
) -> Result<Vec<Value>, NoteError> {
    let rows = diesel::sql_query(
        "SELECT id::text AS id, name, version, updated_at \
         FROM app_note_groups WHERE owner_id = $1 \
         ORDER BY lower(name) ASC, created_at ASC",
    )
    .bind::<Text, _>(owner)
    .load::<GroupRow>(conn)
    .map_err(db_error)?;
    Ok(rows.into_iter().map(group_json).collect())
}

pub(crate) fn load_prefs(
    conn: &mut PgConnection,
    owner: &str,
) -> Result<Value, NoteError> {
    let rows = diesel::sql_query(
        "SELECT view_mode, hidden, selected_group_id, version, updated_at \
         FROM app_note_user_prefs WHERE owner_id = $1",
    )
    .bind::<Text, _>(owner)
    .load::<PrefsRow>(conn)
    .map_err(db_error)?;
    if let Some(row) = rows.into_iter().next() {
        return Ok(prefs_json(row));
    }
    let now = diesel::sql_query("SELECT NOW() AS updated_at")
        .load::<TimestampRow>(conn)
        .map_err(db_error)?
        .into_iter()
        .next()
        .map(|row| row.updated_at)
        .unwrap_or_else(Utc::now);
    Ok(json!({
        "view_mode": "board",
        "hidden": false,
        "selected_group_id": "all",
        "version": 0,
        "updated_at": rfc3339(now),
    }))
}

pub(crate) fn notes_payload(
    conn: &mut PgConnection,
    who: &Caller,
) -> Result<Value, NoteError> {
    let sql = format!(
        "SELECT {NOTE_COLUMNS} {NOTE_JOINS} WHERE {ACCESS_WHERE} \
         ORDER BY n.updated_at DESC LIMIT 200"
    );
    let rows = diesel::sql_query(sql.as_str())
        .bind::<Text, _>(&who.key)
        .bind::<Text, _>(&who.uuid)
        .load::<NoteRow>(conn)
        .map_err(db_error)?;
    let notes: Vec<Value> = rows.into_iter().map(note_json).collect();
    let groups = list_groups(conn, &who.key)?;
    let preferences = load_prefs(conn, &who.key)?;
    Ok(json!({
        "notes": notes,
        "groups": groups,
        "preferences": preferences,
    }))
}
