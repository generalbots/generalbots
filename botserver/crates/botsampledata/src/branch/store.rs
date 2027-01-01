use super::*;
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{BigInt, Nullable, Text, Uuid as SqlUuid};
use diesel::OptionalExtension;
use uuid::Uuid;

/// One ledger row; `row_hash` is the md5 captured right after the seed.
#[derive(diesel::QueryableByName)]
struct LedgerRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    module: String,
    #[diesel(sql_type = Text)]
    table_name: String,
    #[diesel(sql_type = SqlUuid)]
    row_id: Uuid,
    #[diesel(sql_type = Nullable<Text>)]
    row_hash: Option<String>,
}

#[derive(diesel::QueryableByName)]
struct HashRow {
    #[diesel(sql_type = Nullable<Text>)]
    hash: Option<String>,
}

#[derive(diesel::QueryableByName)]
struct RunRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    status: String,
    #[diesel(sql_type = Text)]
    banner: String,
    #[diesel(sql_type = Text)]
    enabled_by: String,
    #[diesel(sql_type = Nullable<Text>)]
    disabled_by: Option<String>,
}

#[derive(diesel::QueryableByName)]
struct CountRow {
    #[diesel(sql_type = Text)]
    module: String,
    #[diesel(sql_type = BigInt)]
    n: i64,
}

/// Operator-visible state of one branch.
pub struct StatusReport {
    pub run: Option<RunSummary>,
    pub counts: Vec<(String, i64)>,
}

pub struct RunSummary {
    pub id: Uuid,
    pub status: String,
    pub banner: String,
    pub enabled_by: String,
    pub disabled_by: Option<String>,
}

/// Result of a purge. `skipped` names rows that were edited or referenced and
/// therefore left untouched; they remain registered for a later `--force` run.
pub struct PurgeReport {
    pub removed: usize,
    pub skipped: Vec<String>,
    pub run_id: Uuid,
}

/// A table name is only ever a compile-time constant in this module; reject
/// anything else before it reaches a formatted `DELETE`/hash statement.
fn safe_table(name: &str) -> Result<&str, String> {
    if !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
        Ok(name)
    } else {
        Err(format!("refusing unsafe table identifier {name:?}"))
    }
}

pub(super) fn table_exists(conn: &mut PgConnection, name: &str) -> bool {
    #[derive(diesel::QueryableByName)]
    struct Exists {
        #[diesel(sql_type = diesel::sql_types::Bool)]
        exists: bool,
    }
    // Resolve the same relation as the unqualified inserts and ledger reads.
    let result: Result<Exists, _> = sql_query("SELECT to_regclass($1) IS NOT NULL AS exists")
        .bind::<Text, _>(name)
        .get_result(conn);
    result.map(|row| row.exists).unwrap_or(false)
}

fn row_hash(conn: &mut PgConnection, table: &str, row_id: Uuid) -> Result<Option<String>, String> {
    let table = safe_table(table)?;
    if !table_exists(conn, table) {
        return Ok(None);
    }
    let key_column = if table == "project_snapshots" { "org_id" } else { "id" };
    let sql = format!(
        "SELECT md5(to_jsonb(t)::text) AS hash FROM {table} t WHERE {key_column} = $1"
    );
    let row: Option<HashRow> = sql_query(sql)
        .bind::<SqlUuid, _>(row_id)
        .get_result(conn)
        .optional()
        .map_err(|e| format!("hash {table}/{row_id}: {e}"))?;
    Ok(row.and_then(|row| row.hash))
}

fn delete_row(conn: &mut PgConnection, table: &str, row_id: Uuid) -> Result<usize, String> {
    let table = safe_table(table)?;
    if !table_exists(conn, table) {
        return Ok(0);
    }
    let key_column = if table == "project_snapshots" { "org_id" } else { "id" };
    // Deleting a session cascades to message_history. Even a forced sample
    // purge must leave replies and sessions used by retained queues intact.
    let sql = if table == "user_sessions" {
        include_str!("common/handoff_session_delete.sql").to_string()
    } else {
        format!("DELETE FROM {table} WHERE {key_column} = $1")
    };
    sql_query(sql)
        .bind::<SqlUuid, _>(row_id)
        .execute(conn)
        .map_err(|e| format!("delete {table}/{row_id}: {e}"))
}

/// Record one seeded row. The hash is taken from the database so it captures
/// every column exactly as stored, not a hand-maintained field list.
pub(super) fn record_object(
    conn: &mut PgConnection,
    run: Uuid,
    branch_id: Uuid,
    module: &str,
    table: &str,
    row_id: Uuid,
) -> Result<(), String> {
    if !table_exists(conn, table) {
        return Ok(());
    }
    let hash = row_hash(conn, table, row_id)?;
    sql_query(
        "INSERT INTO sample_data_objects \
         (marker, seed_run, branch_id, module, table_name, row_id, row_hash) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) \
         ON CONFLICT (table_name, row_id) DO NOTHING",
    )
    .bind::<Text, _>(MARKER)
    .bind::<SqlUuid, _>(run)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<Text, _>(module)
    .bind::<Text, _>(table)
    .bind::<SqlUuid, _>(row_id)
    .bind::<Nullable<Text>, _>(hash.as_deref())
    .execute(conn)
    .map_err(|e| format!("register {table}/{row_id}: {e}"))?;
    Ok(())
}

/// Create or reactivate the branch's run row and return its id.
pub(super) fn ensure_run(
    conn: &mut PgConnection,
    branch_id: Uuid,
    actor: &str,
) -> Result<Uuid, String> {
    #[derive(diesel::QueryableByName)]
    struct IdRow {
        #[diesel(sql_type = SqlUuid)]
        id: Uuid,
    }
    let id = run_id(branch_id);
    let row: IdRow = sql_query(
        "INSERT INTO sample_data_runs \
         (id, marker, branch_id, status, banner, enabled_by, created_at, updated_at) \
         VALUES ($1, $2, $3, 'enabled', $4, $5, NOW(), NOW()) \
         ON CONFLICT (marker, branch_id) DO UPDATE SET \
             status = 'enabled', banner = EXCLUDED.banner, \
             enabled_by = EXCLUDED.enabled_by, disabled_by = NULL, updated_at = NOW() \
         RETURNING id",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<Text, _>(MARKER)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<Text, _>(BANNER)
    .bind::<Text, _>(actor)
    .get_result(conn)
    .map_err(|e| format!("prepare sample run: {e}"))?;
    Ok(row.id)
}

pub(super) fn status(conn: &mut PgConnection, branch_id: Uuid) -> Result<StatusReport, String> {
    let run: Option<RunRow> = sql_query(
        "SELECT id, status, banner, enabled_by, disabled_by \
         FROM sample_data_runs WHERE marker = $1 AND branch_id = $2",
    )
    .bind::<Text, _>(MARKER)
    .bind::<SqlUuid, _>(branch_id)
    .get_result(conn)
    .optional()
    .map_err(|e| format!("read sample run: {e}"))?;

    let rows: Vec<CountRow> = sql_query(
        "SELECT module, count(*) AS n FROM sample_data_objects \
         WHERE marker = $1 AND branch_id = $2 GROUP BY module ORDER BY module",
    )
    .bind::<Text, _>(MARKER)
    .bind::<SqlUuid, _>(branch_id)
    .load(conn)
    .map_err(|e| format!("count sample objects: {e}"))?;

    Ok(StatusReport {
        run: run.map(|row| RunSummary {
            id: row.id,
            status: row.status,
            banner: row.banner,
            enabled_by: row.enabled_by,
            disabled_by: row.disabled_by,
        }),
        counts: rows.into_iter().map(|row| (row.module, row.n)).collect(),
    })
}

/// Child tables first, so a referenced parent is attempted only after its
/// registered children had a chance to go.
fn table_rank(table: &str) -> u8 {
    match table {
        "identity_signed_documents" | "identity_kyc_decisions" => 0,
        "identity_signatures" | "identity_kyc_workflows" | "identity_faces" => 1,
        "identity_documents" => 2,
        "identity_profiles" => 3,
        // Remove children before parent updates change registered hashes.
        "xrm_attachments" | "xrm_tasks" | "xrm_notes" | "xrm_activities" => 0,
        "xrm_deals" => 1,
        "xrm_leads" => 2,
        "xrm_contacts" | "xrm_pipeline_stages" => 3,
        "xrm_accounts" | "xrm_pipelines" => 4,
        "product_prices" | "product_stock" | "product_variations" => 0,
        "billing_invoice_items" | "calendar_events" => 1,
        "dashboard_widgets"
        | "billing_quote_items"
        | "calendar_event_attendees"
        | "calendar_event_reminders"
        | "calendar_resource_bookings"
        | "calendar_shares" => 0,
        "user_sessions" => 3, // After handoff_queue (2) and its events (1).
        "handoff_events" | "canvas_elements" | "workspace_pages" | "translation_jobs" => 1,
        "approval_requests" | "research_findings" | "okr_key_results" => 1,
        "player_playlist_items" | "player_playback_events" | "okr_objectives" => 1,
        // Meet children are removed before their room/meeting/schedule parents.
        "meeting_transcriptions"
        | "meeting_chat_messages"
        | "minutes_actions" => 0,
        "meeting_polls" => 0,
        "meeting_participants" | "meeting_recordings" | "meetings" => 1,
        "people_person_skills" | "people_time_off" => 0,
        "people" => 1,
        "people_skills" => 2,
        "scheduled_meetings" | "meet_minutes" => 2,
        "meeting_rooms" => 3,
        "agent_spans" => 0,
        "agent_runs" => 1,
        "agent_schedules" => 3,
        _ => 2,
    }
}

/// Delete only registered rows. Edited rows and rows a real record still
/// references are reported and left in place, never forced by a broad scan.
pub(super) fn purge(
    conn: &mut PgConnection,
    branch_id: Uuid,
    force: bool,
    actor: &str,
) -> Result<PurgeReport, String> {
    purge_scoped(conn, branch_id, None, force, actor)
}

/// Delete only registered rows of one module (for example `pos`), leaving
/// other modules and every unregistered business row untouched.
pub(super) fn purge_module(
    conn: &mut PgConnection,
    branch_id: Uuid,
    module: &str,
    force: bool,
    actor: &str,
) -> Result<PurgeReport, String> {
    purge_scoped(conn, branch_id, Some(module), force, actor)
}

fn purge_scoped(
    conn: &mut PgConnection,
    branch_id: Uuid,
    module_filter: Option<&str>,
    force: bool,
    actor: &str,
) -> Result<PurgeReport, String> {
    let run: Option<RunRow> = sql_query(
        "SELECT id, status, banner, enabled_by, disabled_by \
         FROM sample_data_runs WHERE marker = $1 AND branch_id = $2",
    )
    .bind::<Text, _>(MARKER)
    .bind::<SqlUuid, _>(branch_id)
    .get_result(conn)
    .optional()
    .map_err(|e| format!("read sample run: {e}"))?;
    let run_id_value = match run {
        Some(ref row) => row.id,
        None => run_id(branch_id),
    };

    let mut ledger: Vec<LedgerRow> = sql_query(
        "SELECT id, module, table_name, row_id, row_hash FROM sample_data_objects \
         WHERE marker = $1 AND branch_id = $2",
    )
    .bind::<Text, _>(MARKER)
    .bind::<SqlUuid, _>(branch_id)
    .load(conn)
    .map_err(|e| format!("read sample ledger: {e}"))?;
    ledger.sort_by_key(|row| table_rank(&row.table_name));

    let mut removed = 0usize;
    let mut skipped = Vec::new();
    for entry in &ledger {
        if module_filter.is_some_and(|module| entry.module.as_str() != module) {
            continue;
        }
        let current = row_hash(conn, &entry.table_name, entry.row_id)?;
        match current {
            None => {
                // The row is already gone; retire its ledger entry.
                remove_ledger(conn, entry.id)?;
            }
            Some(hash) if !force && entry.row_hash.as_deref() != Some(hash.as_str()) => {
                skipped.push(format!("edited: {}/{}", entry.table_name, entry.row_id));
            }
            Some(_) => match delete_row(conn, &entry.table_name, entry.row_id) {
                Ok(0) if entry.table_name == "user_sessions" => {
                    skipped.push(format!("referenced or unowned: user_sessions/{}", entry.row_id));
                }
                Ok(_) => {
                    removed += 1;
                    remove_ledger(conn, entry.id)?;
                }
                Err(error) => skipped.push(format!(
                    "referenced: {}/{} ({error})",
                    entry.table_name, entry.row_id
                )),
            },
        }
    }

    let remaining = count_ledger(conn, branch_id)?;
    let status = if module_filter.is_some() && remaining > 0 {
        "enabled"
    } else if skipped.is_empty() {
        "disabled"
    } else {
        "disabled_with_conflicts"
    };
    sql_query(
        "UPDATE sample_data_runs SET status = $3, disabled_by = $4, updated_at = NOW() \
         WHERE marker = $1 AND branch_id = $2",
    )
    .bind::<Text, _>(MARKER)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<Text, _>(status)
    .bind::<Text, _>(actor)
    .execute(conn)
    .map_err(|e| format!("update sample run: {e}"))?;

    Ok(PurgeReport {
        removed,
        skipped,
        run_id: run_id_value,
    })
}

fn count_ledger(conn: &mut PgConnection, branch_id: Uuid) -> Result<i64, String> {
    #[derive(diesel::QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = BigInt)]
        n: i64,
    }
    let row: CountRow = sql_query(
        "SELECT count(*)::bigint AS n FROM sample_data_objects \
         WHERE marker = $1 AND branch_id = $2",
    )
    .bind::<Text, _>(MARKER)
    .bind::<SqlUuid, _>(branch_id)
    .get_result(conn)
    .map_err(|e| format!("count sample objects: {e}"))?;
    Ok(row.n)
}

fn remove_ledger(conn: &mut PgConnection, ledger_id: Uuid) -> Result<(), String> {
    sql_query("DELETE FROM sample_data_objects WHERE id = $1")
        .bind::<SqlUuid, _>(ledger_id)
        .execute(conn)
        .map_err(|e| format!("remove ledger {ledger_id}: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod purge_order_tests {
    use super::table_rank;

    #[test]
    fn deletes_dependents_before_foreign_keys_change_tracked_rows() {
        for chain in [
            &["xrm_activities", "xrm_deals", "xrm_leads", "xrm_contacts", "xrm_accounts"][..],
            &["xrm_leads", "xrm_pipeline_stages", "xrm_pipelines"],
            &["identity_kyc_decisions", "identity_kyc_workflows", "identity_profiles"],
            &["calendar_resource_bookings", "calendar_events", "calendars"],
            &["calendar_resource_bookings", "calendar_resources"],
            &["meeting_transcriptions", "meeting_recordings", "meeting_rooms"],
            &["meeting_chat_messages", "meeting_participants", "meeting_rooms"],
            &["meeting_polls", "meetings", "meeting_rooms"],
            &["meetings", "scheduled_meetings", "meeting_rooms"],
            &["minutes_actions", "meet_minutes", "meeting_rooms"],
            &["agent_spans", "agent_runs", "agent_schedules"],
            &["handoff_events", "handoff_queue", "user_sessions"],
            &["workspace_pages", "workspaces"],
        ] {
            for pair in chain.windows(2) {
                assert!(table_rank(pair[0]) < table_rank(pair[1]), "{pair:?}");
            }
        }
    }
}
