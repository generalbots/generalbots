//! #3375 — AutoTask outcomes as reviewable key-result check-ins.
//!
//! A finished checkpoint is not progress by itself. This module reads what a
//! bound run actually measured (the ledger row, the source output and the
//! date), proposes a check-in only when the attempt succeeded with a value, and
//! persists the proposal only when the owner confirms it. `goal_runs`
//! `auto_check_in` is the explicit measurement policy: a run without it always
//! waits for review.
//!
//! Idempotency has two halves:
//!   * the ledger slot is unique, so a replayed checkpoint can never become a
//!     second proposal, and an applied slot also records its `checkin_source`
//!     on the ledger row;
//!   * every applied check-in starts with `goal-run:<run>:<slot>` and the apply
//!     transaction holds an advisory lock on that whole-token marker, so a
//!     retried or double-clicked approval answers `already_applied` instead of
//!     moving the key result twice.
//!
//! Corrections and reversals are new rows, never edits: the history keeps the
//! approval (`review`), the correction (`review_correction`) and the reversal
//! (`review_reversal`) next to the original auto/manual check-ins. A reviewed
//! or corrected approval and an automatic check-in can all be reversed.
//!
//! Split so no file reaches the 450-line limit: `types` (rows and JSON),
//! `scope` (reads that validate the tenant/branch), `apply` and `reverse`.

mod apply;
mod reverse;
mod scope;
mod types;

pub use apply::{apply_autotask_outcome, ApplyBody};
pub use reverse::{reverse_autotask_outcome, ReverseBody};

use super::*;
use scope as outcome_scope;
use serde_json::{json, Value};

/// Source of an owner-approved AutoTask outcome.
pub const CHECKIN_SOURCE_REVIEW: &str = "review";
/// Source of a corrected approval.
pub const CHECKIN_SOURCE_CORRECTION: &str = "review_correction";
/// Source of a reversal of an approved outcome.
pub const CHECKIN_SOURCE_REVERSAL: &str = "review_reversal";

/// Stable marker that makes one ledger slot one applied check-in.
pub(crate) fn marker(run_id: &str, slot: i64) -> String {
    format!("goal-run:{run_id}:{slot}")
}

/// Whether the applied check-ins already carry this ledger slot's marker.
///
/// A note is `goal-run:<run>:<slot> reviewed …` (or the auto variant), never
/// the bare marker, so the comparison has to be a substring match — exactly
/// what `marker_exists` does in SQL (#3375).
fn note_has_marker(notes: &[String], run_id: &str, slot: i64) -> bool {
    let marker_text = marker(run_id, slot);
    notes
        .iter()
        .any(|note| note.split_whitespace().next() == Some(marker_text.as_str()))
}

/// `GET /api/goals/key-results/:id/autotask` — everything the review needs.
pub async fn get_autotask_outcome(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(key_result): Path<Uuid>,
) -> Result<Json<Value>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let viewer_id = user.user_id;
    let is_admin = user.is_admin();

    let payload = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let scope = outcome_scope::load_scope(&mut conn, org_id, branch_id, key_result)?
            .ok_or_else(|| GoalsError::NotFound(key_result.to_string()))?;
        let run = outcome_scope::load_run(&mut conn, key_result)?;
        let checkpoints = match &run {
            Some(run) => outcome_scope::load_checkpoints(&mut conn, &run.id)?,
            None => Vec::new(),
        };
        let history = outcome_scope::load_history(&mut conn, key_result)?;
        let applied: Vec<String> = history
            .iter()
            .filter_map(|row| row.note.clone())
            .collect();
        let reversed: std::collections::HashSet<String> = history
            .iter()
            .filter(|row| row.source == CHECKIN_SOURCE_REVERSAL)
            .filter_map(|row| row.note.as_deref())
            .filter_map(|note| note.strip_prefix("reversal-of:"))
            .filter_map(|rest| rest.split_whitespace().next())
            .map(str::to_string)
            .collect();
        let proposal = checkpoints.iter().find(|checkpoint| {
            checkpoint.outcome == "succeeded"
                && checkpoint.finished_at.is_some()
                && checkpoint.value.is_some()
                && checkpoint.checkin_source.is_none()
                && run
                    .as_ref()
                    .map_or(false, |run| !note_has_marker(&applied, &run.id, checkpoint.slot))
        });
        let task = match &run {
            Some(run) if run.status == "paused" && run.reason.as_deref() == Some("failure_limit") => {
                match run.last_slot {
                    Some(slot) => {
                        let task_id = super::run_failure::escalation_task_id(&run.id, slot);
                        diesel::sql_query("SELECT id, title, status FROM tasks WHERE id = $1")
                            .bind::<diesel::sql_types::Uuid, _>(task_id)
                            .get_result::<types::TaskRow>(&mut conn)
                            .optional()
                            .map_err(|error| GoalsError::Database(error.to_string()))?
                    }
                    None => None,
                }
            }
            _ => None,
        };
        let evidence: Vec<Value> = checkpoints
            .iter()
            .map(|checkpoint| {
                let applied_marker = checkpoint.checkin_source.is_some()
                    || run
                        .as_ref()
                        .map(|run| note_has_marker(&applied, &run.id, checkpoint.slot))
                        .unwrap_or(false);
                json!({
                    "slot": checkpoint.slot,
                    "started_at": checkpoint.started_at,
                    "finished_at": checkpoint.finished_at,
                    "outcome": checkpoint.outcome,
                    "reason": checkpoint.reason,
                    "output": checkpoint.output,
                    "value": checkpoint.value,
                    "checkin_source": checkpoint.checkin_source,
                    "applied": applied_marker,
                })
            })
            .collect();
        let proposal = proposal.map(|checkpoint| {
            json!({
                "run_id": run.as_ref().map(|run| run.id.clone()),
                "slot": checkpoint.slot,
                "measured_at": checkpoint.finished_at,
                "value": checkpoint.value,
                "unit": scope.unit,
                "output": checkpoint.output,
                "checkin_source": checkpoint.checkin_source,
                "previous_value": scope.current_value,
            })
        });
        let history: Vec<Value> = history
            .iter()
            .map(|row| {
                json!({
                    "id": row.id,
                    "user_id": row.user_id,
                    "user_name": row.user_name,
                    "previous_value": row.previous_value,
                    "new_value": row.new_value,
                    "note": row.note,
                    "source": row.source,
                    "reversed": reversed.contains(&row.id.to_string()),
                    "created_at": row.created_at,
                })
            })
            .collect();
        Ok::<_, GoalsError>(json!({
            "key_result": {
                "id": key_result,
                "title": scope.key_result_title,
                "objective_id": scope.objective_id,
                "objective_title": scope.objective_title,
                "owner_id": scope.key_result_owner,
                "owner_name": scope.owner_name,
                "unit": scope.unit,
                "baseline": scope.start_value,
                "current": scope.current_value,
                "target": scope.target_value,
                "status": scope.kr_status,
                "archived": scope.archived_at.is_some(),
                "department_id": scope.department_id,
                "team_id": scope.team_id,
            },
            "run": run.as_ref().map(types::run_json),
            "evidence": evidence,
            "proposal": proposal,
            "history": history,
            "task": task.map(|task| json!({
                "id": task.id,
                "title": task.title,
                "status": task.status,
            })),
            "can_apply": types::can_apply(&scope, viewer_id, is_admin),
        }))
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;

    Ok(Json(payload))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replayed_ledger_slot_matches_the_marker_inside_the_note() {
        let notes = vec![
            "goal-run:run-1:3 reviewed AutoTask outcome: ok".to_string(),
            "goal-run:run-1:4 auto check-in (restock)".to_string(),
        ];
        assert!(note_has_marker(&notes, "run-1", 3));
        assert!(note_has_marker(&notes, "run-1", 4));
        assert!(!note_has_marker(&notes, "run-1", 5));
        assert!(!note_has_marker(&notes, "run-2", 3));
    }

    #[test]
    fn slot_number_is_a_whole_token_not_a_prefix() {
        let notes = vec!["goal-run:run-1:30 reviewed AutoTask outcome: ok".to_string()];
        assert!(!note_has_marker(&notes, "run-1", 3));
        assert!(note_has_marker(&notes, "run-1", 30));
    }
}
