//! Read helpers of the AutoTask outcome review (#3375).
//!
//! Every read is scoped by the handler's `(org, branch)` and joins the key
//! result it belongs to, so a run of another tenant can never be proposed.

use super::types::{CheckInRow, CheckpointRow, RunRow, ScopeRow};
use crate::goals::*;
use diesel::sql_types::{Text, Uuid as SqlUuid};

pub(super) fn load_scope(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    key_result: Uuid,
) -> Result<Option<ScopeRow>, GoalsError> {
    diesel::sql_query(
        "SELECT k.objective_id, o.owner_id AS objective_owner, o.title AS objective_title, \
                k.title AS key_result_title, k.owner_id AS key_result_owner, \
                COALESCE(NULLIF(u.username, ''), u.email) AS owner_name, k.unit, \
                k.start_value::double precision AS start_value, \
                k.current_value::double precision AS current_value, \
                k.target_value::double precision AS target_value, \
                k.weight::double precision AS weight, k.scoring_type, \
                k.status AS kr_status, o.archived_at, o.department_id, o.team_id \
           FROM okr_key_results k \
           JOIN okr_objectives o ON o.id = k.objective_id \
           LEFT JOIN users u ON u.id = k.owner_id \
          WHERE k.id = $1 AND k.org_id = $2 AND k.branch_id = $3",
    )
    .bind::<SqlUuid, _>(key_result)
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(branch_id)
    .get_result::<ScopeRow>(conn)
    .optional()
    .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(super) fn load_run(
    conn: &mut PgConnection,
    key_result: Uuid,
) -> Result<Option<RunRow>, GoalsError> {
    diesel::sql_query(
        "SELECT r.id::text AS id, r.status, r.reason, r.auto_check_in, r.program_ref, \
                r.last_run_at, r.next_checkpoint_at, r.last_output, r.last_slot, \
                r.failure_count, r.max_failures \
           FROM goal_runs r WHERE r.key_result_id = $1 \
          ORDER BY (r.status = 'running') DESC, r.created_at DESC LIMIT 1",
    )
    .bind::<SqlUuid, _>(key_result)
    .get_result::<RunRow>(conn)
    .optional()
    .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(super) fn load_checkpoints(
    conn: &mut PgConnection,
    run_id: &str,
) -> Result<Vec<CheckpointRow>, GoalsError> {
    diesel::sql_query(
        "SELECT slot, started_at, finished_at, outcome, reason, output, \
                value::double precision AS value, checkin_source \
           FROM goal_run_checkpoints WHERE run_id = $1::uuid \
          ORDER BY slot DESC LIMIT 8",
    )
    .bind::<Text, _>(run_id)
    .load::<CheckpointRow>(conn)
    .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(super) fn load_history(
    conn: &mut PgConnection,
    key_result: Uuid,
) -> Result<Vec<CheckInRow>, GoalsError> {
    diesel::sql_query(
        "SELECT c.id, c.user_id, c.previous_value::double precision AS previous_value, \
                c.new_value::double precision AS new_value, c.note, c.source, c.created_at, \
                COALESCE(NULLIF(u.username, ''), u.email) AS user_name \
           FROM okr_checkins c LEFT JOIN users u ON u.id = c.user_id \
          WHERE c.key_result_id = $1 ORDER BY c.created_at DESC LIMIT 20",
    )
    .bind::<SqlUuid, _>(key_result)
    .load::<CheckInRow>(conn)
    .map_err(|error| GoalsError::Database(error.to_string()))
}

/// Finds an applied check-in by its marker.
///
/// The marker is the first token of the note, and the token comparison is
/// exact: `goal-run:run-1:3` must not match a checkpoint `…:30` (#3375).
pub(super) fn marker_exists(
    conn: &mut PgConnection,
    key_result: Uuid,
    marker: &str,
) -> Result<Option<Uuid>, GoalsError> {
    use super::types::UuidRow;
    diesel::sql_query(
        "SELECT id FROM okr_checkins \
          WHERE key_result_id = $1 AND split_part(note, ' ', 1) = $2 LIMIT 1",
    )
    .bind::<SqlUuid, _>(key_result)
    .bind::<Text, _>(marker)
    .get_result::<UuidRow>(conn)
    .optional()
    .map(|row| row.map(|row| row.id))
    .map_err(|error| GoalsError::Database(error.to_string()))
}

/// Every check-in note of a key result, independent of the UI history window.
///
/// The review proves a checkpoint was applied from these notes, so it must not
/// miss a marker just because twenty newer check-ins pushed it out of
/// `load_history` (#3375).
pub(super) fn load_applied_notes(
    conn: &mut PgConnection,
    key_result: Uuid,
) -> Result<Vec<String>, GoalsError> {
    #[derive(Debug, diesel::QueryableByName)]
    struct NoteRow {
        #[diesel(sql_type = Text)]
        note: String,
    }
    diesel::sql_query(
        "SELECT note FROM okr_checkins \
          WHERE key_result_id = $1 AND note IS NOT NULL",
    )
    .bind::<SqlUuid, _>(key_result)
    .load::<NoteRow>(conn)
    .map(|rows| rows.into_iter().map(|row| row.note).collect())
    .map_err(|error| GoalsError::Database(error.to_string()))
}
