//! Check-in writes of a goal run, split from `run_store.rs` (#3249).
//!
//! One checkpoint is one transaction: the ledger row is finished and, when the
//! engine demanded it, one check-in is inserted and the key result moves. The
//! module also owns the read-only gate the archived lifecycle needs — an
//! objective in the archive accepts no auto check-in, so the run is paused
//! instead of moving a frozen key result.

use super::run_state::RunSlot;
use super::*;
use diesel::sql_types::{Bool, Double, Nullable, Text, Uuid as SqlUuid};

/// Reason a run is paused because the objective it feeds was archived (#3249).
pub(super) const REASON_OBJECTIVE_ARCHIVED: &str = "objective_archived";

/// Whether the objective that owns a key result is archived (#3249).
pub(super) fn objective_archived(
    conn: &mut PgConnection,
    key_result: Uuid,
) -> Result<bool, diesel::result::Error> {
    #[derive(Debug, QueryableByName)]
    struct ArchivedRow {
        #[diesel(sql_type = Bool)]
        archived: bool,
    }
    diesel::sql_query(
        "SELECT (objective.archived_at IS NOT NULL) AS archived \
           FROM okr_key_results key_result \
           JOIN okr_objectives objective ON objective.id = key_result.objective_id \
          WHERE key_result.id = $1",
    )
    .bind::<SqlUuid, _>(key_result)
    .get_result::<ArchivedRow>(conn)
    .optional()
    .map(|row| row.map(|row| row.archived).unwrap_or(false))
}

/// Inserts the `source=auto|demo` check-in and moves the key result.
pub(super) fn write_check_in(
    conn: &mut PgConnection,
    run: &RunSlot,
    scope: (Uuid, Uuid, Uuid),
    key_result: Uuid,
    value: f64,
    source: &str,
    slot: i64,
) -> Result<(), diesel::result::Error> {
    let (org, branch, bot) = scope;
    let previous = key_result_current_value(conn, key_result)?;
    // The `goal-run:<run>:<slot>` marker is what makes one ledger slot one
    // check-in, in the history and in the review dedupe (#3375).
    let marker = format!("goal-run:{}:{}", run.id, slot);
    let note = match source {
        super::run_policy::CHECKIN_SOURCE_DEMO => {
            format!("{marker} demo checkpoint")
        }
        _ => format!(
            "{marker} auto check-in ({})",
            run.program_ref
                .as_ref()
                .map(|program| program.name.clone())
                .unwrap_or_else(|| "metric source".to_string())
        ),
    };
    diesel::sql_query(
        "INSERT INTO okr_checkins \
            (org_id, branch_id, bot_id, key_result_id, user_id, previous_value, new_value, note, source) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind::<SqlUuid, _>(org)
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(bot)
    .bind::<SqlUuid, _>(key_result)
    .bind::<SqlUuid, _>(run.user_id)
    .bind::<Nullable<Double>, _>(previous)
    .bind::<Double, _>(value)
    .bind::<Text, _>(note)
    .bind::<Text, _>(source)
    .execute(conn)?;
    let key_result_status = match run.target_value {
        Some(target) => {
            let input = KeyResultScoreInput::new(
                run.scoring_type,
                run.start_value.unwrap_or(target),
                target,
                value,
                1.0,
            );
            key_result_status_for_input(&input).to_str()
        }
        None => "in_progress",
    };
    diesel::sql_query(
        "UPDATE okr_key_results SET current_value = $2, status = $3, updated_at = NOW() \
          WHERE id = $1",
    )
    .bind::<SqlUuid, _>(key_result)
    .bind::<Double, _>(value)
    .bind::<Text, _>(key_result_status)
    .execute(conn)?;
    Ok(())
}

fn key_result_current_value(
    conn: &mut PgConnection,
    key_result: Uuid,
) -> Result<Option<f64>, diesel::result::Error> {
    #[derive(Debug, QueryableByName)]
    struct ValueRow {
        #[diesel(sql_type = Double)]
        current_value: f64,
    }
    diesel::sql_query(
        "SELECT current_value::double precision AS current_value \
         FROM okr_key_results WHERE id = $1",
    )
    .bind::<SqlUuid, _>(key_result)
    .get_result::<ValueRow>(conn)
    .optional()
    .map(|row| row.map(|row| row.current_value))
}
