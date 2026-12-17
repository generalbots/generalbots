//! Human escalation when a goal run exhausts its failure budget (#3222).
//!
//! The checkpoint engine pauses a run at `failure_limit` (#3226) but the pause
//! itself was only visible in the Runs tab. This module turns that pause into
//! the two records the epic promises:
//!
//! * one `okr_alerts` row for the key-result owner (`rule_kind = run_failed`,
//!   `code = goal_run_failure_limit`), deduplicated by the live-alert index;
//! * one human **Task** in the Tasks app with the failure context and the
//!   objective/key-result identifiers, assigned to the same owner.
//!
//! Both writes are idempotent: the alert uses `ON CONFLICT DO NOTHING` on the
//! live index, and the task id is derived deterministically from the run and
//! the pausing slot so a retried record cannot create a second task. The
//! decision itself is pure ([`failure_notice`]) and covered by
//! `run_failure_tests.rs`.

use super::run_policy::REASON_FAILURE_LIMIT;
use super::run_state::{RunSlot, SlotOutcome};
use super::*;
use diesel::sql_types::{Array, Jsonb, Nullable, Text, Uuid as SqlUuid};

/// `okr_alerts.rule_kind` for a run that exhausted its failure budget.
pub const RUN_FAILURE_RULE_KIND: &str = "run_failed";
/// Stable machine code the UI/localization reads; never prose.
pub const RUN_FAILURE_CODE: &str = "goal_run_failure_limit";
/// A paused AutoTask is an operational failure, not an informational nudge.
pub const RUN_FAILURE_SEVERITY: &str = "critical";
/// Namespace for the deterministic human-task id.
const RUN_FAILURE_TASK_NAMESPACE: Uuid = Uuid::from_u128(0x6f6b725f_6175_746f_6173_6b5f6661696c);

/// Everything a failure notice needs, derived from the run and its outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunFailureNotice {
    pub run_id: String,
    pub slot: i64,
    pub objective_id: Option<Uuid>,
    pub key_result_id: Uuid,
    pub failure_count: u32,
    pub max_failures: u32,
    pub program_ref: Option<String>,
    pub output: String,
}

impl RunFailureNotice {
    /// Id of the human task this notice owns. Stable for the same run slot, so
    /// a retry or a duplicate record is a no-op rather than a second task.
    #[must_use]
    pub fn task_id(&self) -> Uuid {
        escalation_task_id(&self.run_id, self.slot)
    }
}

/// The deterministic task id of the escalation of `(run, slot)`. Exposed so the
/// AutoTask review can link the bound task of a paused run without recreating
/// the task (#3375).
#[must_use]
pub fn escalation_task_id(run_id: &str, slot: i64) -> Uuid {
    Uuid::new_v5(
        &RUN_FAILURE_TASK_NAMESPACE,
        format!("goal-run-failure:{run_id}:{slot}").as_bytes(),
    )
}

/// The failure path, as a pure decision: only the attempt that pauses a run at
/// `failure_limit` escalates. A failure below the budget retries, a manual
/// pause has no run failure, and the checkpoint-budget pause is a different
/// condition (the owner is not being handed broken work).
#[must_use]
pub fn failure_notice(
    run: &RunSlot,
    outcome: &SlotOutcome,
    slot: i64,
) -> Option<RunFailureNotice> {
    if !outcome.failed || outcome.status != "paused" {
        return None;
    }
    if outcome.reason.as_deref() != Some(REASON_FAILURE_LIMIT) {
        return None;
    }
    let key_result_id = run.key_result_id?;
    Some(RunFailureNotice {
        run_id: run.id.clone(),
        slot,
        objective_id: run.objective_id,
        key_result_id,
        failure_count: outcome
            .failure_count
            .unwrap_or_else(|| run.failure_count.saturating_add(1)),
        max_failures: run.max_failures,
        program_ref: run
            .program_ref
            .as_ref()
            .map(|program| program.name.clone()),
        output: outcome.output.clone(),
    })
}

/// Payload stored on the alert row (machine values only; the client localizes).
#[must_use]
pub fn alert_payload(notice: &RunFailureNotice) -> serde_json::Value {
    serde_json::json!({
        "run_id": notice.run_id,
        "slot": notice.slot,
        "objective_id": notice.objective_id,
        "key_result_id": notice.key_result_id,
        "failure_count": notice.failure_count,
        "max_failures": notice.max_failures,
        "program_ref": notice.program_ref,
        "last_output": notice.output,
    })
}

/// Owner, titles and the objective read from the database when the notice is
/// persisted. Kept separate so the wording below is a pure function.
#[derive(Debug, Clone)]
pub(crate) struct NoticeScope {
    pub(super) owner_id: Uuid,
    pub(super) objective_id: Uuid,
    pub(super) objective_title: String,
    pub(super) key_result_title: String,
}

/// Human-readable task body: the failure context plus the two identifiers that
/// link it back to the objective and key result.
#[must_use]
pub(crate) fn task_description(notice: &RunFailureNotice, scope: &NoticeScope) -> String {
    let program = notice
        .program_ref
        .as_deref()
        .map(|name| format!("tool:{name}"))
        .unwrap_or_else(|| "metric source".to_string());
    let output = notice.output.trim();
    let output = if output.is_empty() {
        "(no output)".to_string()
    } else if output.chars().count() > 800 {
        format!("{}…", output.chars().take(800).collect::<String>())
    } else {
        output.to_string()
    };
    format!(
        "The AutoTask for key result \"{}\" ({}) in objective \"{}\" ({}) paused after {} consecutive failures (limit {}).\n\n\
         Run: {}\nCheckpoint slot: {}\nProgram: {}\n\n\
         Last output:\n{}\n\n\
         Fix the program or the data source, then resume the run in Goals › Runs.",
        scope.key_result_title,
        notice.key_result_id,
        scope.objective_title,
        scope.objective_id,
        notice.failure_count,
        notice.max_failures,
        notice.run_id,
        notice.slot,
        program,
        output
    )
}

/// Persists the escalation for one paused attempt. Returns the task id when a
/// notice was written (or already existed) and `None` when this outcome is not
/// a failure-limit pause.
pub(crate) fn record_failure_notice(
    conn: &mut PgConnection,
    run: &RunSlot,
    slot: i64,
    outcome: &SlotOutcome,
) -> Result<Option<Uuid>, diesel::result::Error> {
    let Some(notice) = failure_notice(run, outcome, slot) else {
        return Ok(None);
    };
    let (Some(org_id), Some(branch_id), Some(bot_id)) =
        (run.org_id, run.branch_id, run.bot_id)
    else {
        log::warn!(
            "goal run {} failed at the budget without an org/branch/bot scope; no escalation",
            notice.run_id
        );
        return Ok(None);
    };
    #[derive(Debug, QueryableByName)]
    struct ScopeRow {
        #[diesel(sql_type = SqlUuid)]
        owner_id: Uuid,
        #[diesel(sql_type = SqlUuid)]
        objective_id: Uuid,
        #[diesel(sql_type = Text)]
        objective_title: String,
        #[diesel(sql_type = Text)]
        key_result_title: String,
    }
    let scope = diesel::sql_query(
        "SELECT k.owner_id, o.id AS objective_id, o.title AS objective_title, \
                k.title AS key_result_title \
           FROM okr_key_results k JOIN okr_objectives o ON o.id = k.objective_id \
          WHERE k.id = $1 AND k.org_id = $2 AND k.branch_id = $3",
    )
    .bind::<SqlUuid, _>(notice.key_result_id)
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(branch_id)
    .get_result::<ScopeRow>(conn)
    .optional()?;
    let Some(scope) = scope else {
        log::warn!(
            "goal run {} failure notice: key result {} is not in the run's scope",
            notice.run_id,
            notice.key_result_id
        );
        return Ok(None);
    };
    let scope = NoticeScope {
        owner_id: scope.owner_id,
        objective_id: scope.objective_id,
        objective_title: scope.objective_title,
        key_result_title: scope.key_result_title,
    };
    let payload = alert_payload(&notice);
    // The live-alert partial index makes this a no-op while the same condition
    // is already open/acked for the key result.
    diesel::sql_query(
        "INSERT INTO okr_alerts \
            (org_id, bot_id, branch_id, rule_id, rule_kind, scope, objective_id, \
             key_result_id, owner_id, severity, code, state, payload, created_at, updated_at) \
         VALUES ($1, $2, $3, NULL, $4, 'key_result', $5, $6, $7, $8, $9, 'open', $10, NOW(), NOW()) \
         ON CONFLICT DO NOTHING",
    )
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(bot_id)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<Text, _>(RUN_FAILURE_RULE_KIND)
    .bind::<Nullable<SqlUuid>, _>(Some(scope.objective_id))
    .bind::<SqlUuid, _>(notice.key_result_id)
    .bind::<SqlUuid, _>(scope.owner_id)
    .bind::<Text, _>(RUN_FAILURE_SEVERITY)
    .bind::<Text, _>(RUN_FAILURE_CODE)
    .bind::<Jsonb, _>(&payload)
    .execute(conn)?;

    let task_id = notice.task_id();
    let tags: Vec<Option<String>> = vec![
        Some("goals".to_string()),
        Some("autotask-failure".to_string()),
        Some(format!("goal-run:{}", notice.run_id)),
        Some(format!("objective:{}", scope.objective_id)),
        Some(format!("key-result:{}", notice.key_result_id)),
    ];
    let title = format!("AutoTask paused: {}", scope.key_result_title);
    let description = task_description(&notice, &scope);
    diesel::sql_query(
        "INSERT INTO tasks \
            (id, title, description, status, priority, assignee_id, reporter_id, tags, \
             created_at, updated_at, branch_id, stage) \
         VALUES ($1, $2, $3, 'todo', 'high', \
                 (SELECT id FROM users WHERE id = $4), \
                 (SELECT id FROM users WHERE id = $5), \
                 $6, NOW(), NOW(), $7, 'plan') \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(task_id)
    .bind::<Text, _>(title)
    .bind::<Text, _>(description)
    .bind::<SqlUuid, _>(scope.owner_id)
    .bind::<SqlUuid, _>(run.user_id)
    .bind::<Array<Nullable<Text>>, _>(tags)
    .bind::<SqlUuid, _>(branch_id)
    .execute(conn)?;
    Ok(Some(task_id))
}
