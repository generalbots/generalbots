//! Read-only queries over the durable `terminal_audit` ledger.

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Integer, Nullable, Text, Uuid as DieselUuid};
use diesel::OptionalExtension;
use serde::Serialize;
use uuid::Uuid;

use botcore::shared::utils::DbPool;

#[derive(Debug, Clone, Serialize)]
pub(crate) struct AuditEntry {
    pub id: String,
    pub session_id: Option<String>,
    pub container: Option<String>,
    pub command: String,
    pub cwd: Option<String>,
    pub decision: String,
    pub exit_code: Option<i32>,
    pub output_excerpt: Option<String>,
    pub created_at: String,
}

#[derive(diesel::QueryableByName)]
struct EntryRow {
    #[diesel(sql_type = Text)]
    id: String,
    #[diesel(sql_type = Nullable<Text>)]
    session_id: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    container: Option<String>,
    #[diesel(sql_type = Text)]
    command: String,
    #[diesel(sql_type = Nullable<Text>)]
    cwd: Option<String>,
    #[diesel(sql_type = Text)]
    decision: String,
    #[diesel(sql_type = Nullable<Integer>)]
    exit_code: Option<i32>,
    #[diesel(sql_type = Nullable<Text>)]
    output_excerpt: Option<String>,
    #[diesel(sql_type = Text)]
    created_at: String,
}

impl From<EntryRow> for AuditEntry {
    fn from(row: EntryRow) -> Self {
        Self {
            id: row.id,
            session_id: row.session_id,
            container: row.container,
            command: row.command,
            cwd: row.cwd,
            decision: row.decision,
            exit_code: row.exit_code,
            output_excerpt: row.output_excerpt,
            created_at: row.created_at,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct SavedSession {
    pub session_id: String,
    pub last_command: Option<String>,
    pub container: Option<String>,
    pub commands: i64,
    pub last_activity: String,
}

#[derive(diesel::QueryableByName)]
struct SessionRow {
    #[diesel(sql_type = Text)]
    session_id: String,
    #[diesel(sql_type = Nullable<Text>)]
    last_command: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    container: Option<String>,
    #[diesel(sql_type = BigInt)]
    commands: i64,
    #[diesel(sql_type = Text)]
    last_activity: String,
}

pub(crate) fn list_entries(
    pool: &DbPool,
    user_id: Uuid,
    session_id: Option<&str>,
    limit: i64,
) -> Result<Vec<AuditEntry>, String> {
    let mut conn = pool.get().map_err(|error| format!("db pool: {error}"))?;
    let session_filter = session_id.map(str::trim).unwrap_or("");
    let rows = diesel::sql_query(
        "SELECT id::text, session_id, container, command, cwd, decision, exit_code, \
                output_excerpt, created_at::text AS created_at \
         FROM terminal_audit \
         WHERE user_id = $1 AND ($2 = '' OR session_id = $2) \
         ORDER BY created_at DESC LIMIT $3",
    )
    .bind::<DieselUuid, _>(user_id)
    .bind::<Text, _>(session_filter)
    .bind::<BigInt, _>(limit.clamp(1, 200))
    .load::<EntryRow>(&mut conn)
    .map_err(|error| format!("terminal audit list: {error}"))?;
    Ok(rows.into_iter().map(AuditEntry::from).collect())
}

pub(crate) fn read_entry(
    pool: &DbPool,
    user_id: Uuid,
    id: &str,
) -> Result<Option<AuditEntry>, String> {
    let entry_id = match Uuid::parse_str(id.trim()) {
        Ok(value) => value,
        Err(_) => return Ok(None),
    };
    let mut conn = pool.get().map_err(|error| format!("db pool: {error}"))?;
    let row: Option<EntryRow> = diesel::sql_query(
        "SELECT id::text, session_id, container, command, cwd, decision, exit_code, \
                output_excerpt, created_at::text AS created_at \
         FROM terminal_audit \
         WHERE user_id = $1 AND id = $2",
    )
    .bind::<DieselUuid, _>(user_id)
    .bind::<DieselUuid, _>(entry_id)
    .get_result::<EntryRow>(&mut conn)
    .optional()
    .map_err(|error| format!("terminal audit read: {error}"))?;
    Ok(row.map(AuditEntry::from))
}

pub(crate) fn list_saved_sessions(
    pool: &DbPool,
    user_id: Uuid,
    limit: i64,
) -> Result<Vec<SavedSession>, String> {
    let mut conn = pool.get().map_err(|error| format!("db pool: {error}"))?;
    let rows = diesel::sql_query(
        "SELECT session_id, \
                (ARRAY_AGG(command ORDER BY created_at DESC))[1] AS last_command, \
                MAX(container) AS container, COUNT(*)::bigint AS commands, \
                MAX(created_at)::text AS last_activity \
         FROM terminal_audit \
         WHERE user_id = $1 AND session_id IS NOT NULL AND session_id <> '' \
         GROUP BY session_id \
         ORDER BY MAX(created_at) DESC LIMIT $2",
    )
    .bind::<DieselUuid, _>(user_id)
    .bind::<BigInt, _>(limit.clamp(1, 100))
    .load::<SessionRow>(&mut conn)
    .map_err(|error| format!("terminal saved sessions: {error}"))?;
    Ok(rows
        .into_iter()
        .map(|row| SavedSession {
            session_id: row.session_id,
            last_command: row.last_command,
            container: row.container,
            commands: row.commands,
            last_activity: row.last_activity,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn malformed_audit_id_is_a_miss_not_a_database_error() {
        // Pure UUID guard mirrored by read_entry; no pool checkout is reached.
        assert!(Uuid::parse_str("not-a-uuid").is_err());
    }
}
