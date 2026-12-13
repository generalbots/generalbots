//! Rows and small projections of the AutoTask outcome review (#3375).

use crate::goals::*;
use chrono::{DateTime, Utc};
use diesel::sql_types::{BigInt, Bool, Double, Integer, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use serde_json::{json, Value};

#[derive(Debug, diesel::QueryableByName)]
pub(super) struct ScopeRow {
    #[diesel(sql_type = SqlUuid)]
    pub(super) objective_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub(super) objective_owner: Uuid,
    #[diesel(sql_type = Text)]
    pub(super) objective_title: String,
    #[diesel(sql_type = Text)]
    pub(super) key_result_title: String,
    #[diesel(sql_type = SqlUuid)]
    pub(super) key_result_owner: Uuid,
    #[diesel(sql_type = Nullable<Text>)]
    pub(super) owner_name: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    pub(super) unit: Option<String>,
    #[diesel(sql_type = Double)]
    pub(super) start_value: f64,
    #[diesel(sql_type = Double)]
    pub(super) current_value: f64,
    #[diesel(sql_type = Double)]
    pub(super) target_value: f64,
    #[diesel(sql_type = Double)]
    pub(super) weight: f64,
    #[diesel(sql_type = Text)]
    pub(super) scoring_type: String,
    #[diesel(sql_type = Text)]
    pub(super) kr_status: String,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub(super) archived_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub(super) department_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub(super) team_id: Option<Uuid>,
    #[diesel(sql_type = Text)]
    pub(super) visibility: String,
}

#[derive(Debug, diesel::QueryableByName)]
pub(super) struct RunRow {
    #[diesel(sql_type = Text)]
    pub(super) id: String,
    #[diesel(sql_type = Text)]
    pub(super) status: String,
    #[diesel(sql_type = Nullable<Text>)]
    pub(super) reason: Option<String>,
    #[diesel(sql_type = Bool)]
    pub(super) auto_check_in: bool,
    #[diesel(sql_type = Nullable<Text>)]
    pub(super) program_ref: Option<String>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub(super) last_run_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub(super) next_checkpoint_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Text>)]
    pub(super) last_output: Option<String>,
    #[diesel(sql_type = Nullable<BigInt>)]
    pub(super) last_slot: Option<i64>,
    #[diesel(sql_type = Integer)]
    pub(super) failure_count: i32,
    #[diesel(sql_type = Integer)]
    pub(super) max_failures: i32,
}

#[derive(Debug, diesel::QueryableByName)]
pub(super) struct CheckpointRow {
    #[diesel(sql_type = BigInt)]
    pub(super) slot: i64,
    #[diesel(sql_type = Timestamptz)]
    pub(super) started_at: DateTime<Utc>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub(super) finished_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Text)]
    pub(super) outcome: String,
    #[diesel(sql_type = Nullable<Text>)]
    pub(super) reason: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    pub(super) output: Option<String>,
    #[diesel(sql_type = Nullable<Double>)]
    pub(super) value: Option<f64>,
    #[diesel(sql_type = Nullable<Text>)]
    pub(super) checkin_source: Option<String>,
}

#[derive(Debug, diesel::QueryableByName)]
pub(super) struct CheckInRow {
    #[diesel(sql_type = SqlUuid)]
    pub(super) id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub(super) user_id: Uuid,
    #[diesel(sql_type = Nullable<Double>)]
    pub(super) previous_value: Option<f64>,
    #[diesel(sql_type = Double)]
    pub(super) new_value: f64,
    #[diesel(sql_type = Nullable<Text>)]
    pub(super) note: Option<String>,
    #[diesel(sql_type = Text)]
    pub(super) source: String,
    #[diesel(sql_type = Timestamptz)]
    pub(super) created_at: DateTime<Utc>,
    #[diesel(sql_type = Nullable<Text>)]
    pub(super) user_name: Option<String>,
}

#[derive(Debug, diesel::QueryableByName)]
pub(super) struct TaskRow {
    #[diesel(sql_type = SqlUuid)]
    pub(super) id: Uuid,
    #[diesel(sql_type = Text)]
    pub(super) title: String,
    #[diesel(sql_type = Text)]
    pub(super) status: String,
}

#[derive(Debug, diesel::QueryableByName)]
pub(super) struct CurrentRow {
    #[diesel(sql_type = Double)]
    pub(super) current_value: f64,
}

#[derive(Debug, diesel::QueryableByName)]
pub(super) struct UuidRow {
    #[diesel(sql_type = SqlUuid)]
    pub(super) id: Uuid,
}

#[derive(Debug, diesel::QueryableByName)]
pub(super) struct CheckpointJoinRow {
    #[diesel(sql_type = Text)]
    pub(super) outcome: String,
    #[diesel(sql_type = Nullable<Double>)]
    pub(super) value: Option<f64>,
    #[diesel(sql_type = Nullable<Text>)]
    pub(super) output: Option<String>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub(super) finished_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Text>)]
    pub(super) checkin_source: Option<String>,
    #[diesel(sql_type = SqlUuid)]
    pub(super) objective_id: Uuid,
}

pub(super) fn run_json(run: &RunRow) -> Value {
    json!({
        "id": run.id,
        "status": run.status,
        "reason": run.reason,
        "auto_check_in": run.auto_check_in,
        "program_ref": run.program_ref,
        "last_run_at": run.last_run_at,
        "next_run_at": run.next_checkpoint_at,
        "last_output": run.last_output,
        "last_slot": run.last_slot,
        "failure_count": run.failure_count,
        "max_failures": run.max_failures,
    })
}

/// Only the key result owner, the objective owner or an admin may review a
/// measured outcome. A unit member who can read the team objective still waits
/// for the owner's decision, which is the "authorized review" the issue asks
/// for.
pub(super) fn can_apply(scope: &ScopeRow, user: Uuid, is_admin: bool) -> bool {
    scope.archived_at.is_none()
        && (is_admin || user == scope.key_result_owner || user == scope.objective_owner)
}

pub(super) fn status_for(scope: &ScopeRow, value: f64) -> String {
    let input = KeyResultScoreInput::new(
        ScoringType::from_label(&scope.scoring_type),
        scope.start_value,
        scope.target_value,
        value,
        scope.weight,
    );
    key_result_status_from_score(key_result_score(&input))
        .to_str()
        .to_string()
}

#[derive(Debug, diesel::QueryableByName)]
pub(super) struct ReverseRow {
    #[diesel(sql_type = Nullable<Double>)]
    pub(super) previous_value: Option<f64>,
    #[diesel(sql_type = Double)]
    pub(super) new_value: f64,
    #[diesel(sql_type = Text)]
    pub(super) source: String,
    #[diesel(sql_type = Nullable<Text>)]
    pub(super) note: Option<String>,
    #[diesel(sql_type = SqlUuid)]
    pub(super) key_result_id: Uuid,
}
