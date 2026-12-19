//! #4270 — Diesel row types for milestone links and gate events.

use chrono::{DateTime, Utc};
use diesel::sql_types::{BigInt, Bool, Double, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use uuid::Uuid;

#[derive(Debug, Clone, diesel::QueryableByName)]
pub(crate) struct MilestoneLinkRecord {
    #[diesel(sql_type = SqlUuid)]
    pub id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub key_result_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub project_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub milestone_id: Uuid,
    #[diesel(sql_type = Nullable<BigInt>)]
    pub milestone_source_uid: Option<i64>,
    #[diesel(sql_type = Text)]
    pub measurement_mode: String,
    #[diesel(sql_type = Nullable<Text>)]
    pub acceptance_criteria: Option<String>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub approver_id: Option<Uuid>,
    #[diesel(sql_type = Bool)]
    pub active: bool,
}

#[derive(Debug, Clone, diesel::QueryableByName)]
pub(crate) struct MilestoneEventRecord {
    #[diesel(sql_type = SqlUuid)]
    pub id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub link_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub project_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub milestone_id: Uuid,
    #[diesel(sql_type = Text)]
    pub event_type: String,
    #[diesel(sql_type = BigInt)]
    pub project_revision: i64,
    #[diesel(sql_type = Nullable<Text>)]
    pub evidence_ref: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    pub note: Option<String>,
    #[diesel(sql_type = SqlUuid)]
    pub actor_id: Uuid,
    #[diesel(sql_type = Timestamptz)]
    pub created_at: DateTime<Utc>,
}

pub(crate) const LINK_COLUMNS: &str = "id, key_result_id, project_id, milestone_id, \
    milestone_source_uid, measurement_mode, acceptance_criteria, approver_id, active";

pub(crate) const EVENT_COLUMNS: &str = "id, link_id, project_id, milestone_id, event_type, \
    project_revision, evidence_ref, note, actor_id, created_at";

#[derive(Debug, Clone, diesel::QueryableByName)]
pub(crate) struct KrScope {
    #[diesel(sql_type = SqlUuid)]
    pub key_result_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub objective_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub key_result_owner: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub objective_owner: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub bot_id: Uuid,
    #[diesel(sql_type = Double)]
    pub start_value: f64,
    #[diesel(sql_type = Double)]
    pub current_value: f64,
    #[diesel(sql_type = Double)]
    pub target_value: f64,
    #[diesel(sql_type = Double)]
    pub weight: f64,
    #[diesel(sql_type = Text)]
    pub scoring_type: String,
}

#[derive(Debug, Clone, diesel::QueryableByName)]
pub(crate) struct LinkContextRow {
    #[diesel(sql_type = SqlUuid)]
    pub link_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub key_result_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub project_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub milestone_id: Uuid,
    #[diesel(sql_type = Nullable<BigInt>)]
    pub milestone_source_uid: Option<i64>,
    #[diesel(sql_type = Text)]
    pub measurement_mode: String,
    #[diesel(sql_type = Nullable<Text>)]
    pub acceptance_criteria: Option<String>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub approver_id: Option<Uuid>,
    #[diesel(sql_type = SqlUuid)]
    pub objective_id: Uuid,
    #[diesel(sql_type = Text)]
    pub objective_title: String,
    #[diesel(sql_type = Text)]
    pub objective_period: String,
    #[diesel(sql_type = Text)]
    pub visibility: String,
    #[diesel(sql_type = SqlUuid)]
    pub objective_owner: Uuid,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub department_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub team_id: Option<Uuid>,
    #[diesel(sql_type = Text)]
    pub key_result_title: String,
    #[diesel(sql_type = SqlUuid)]
    pub key_result_owner: Uuid,
    #[diesel(sql_type = Nullable<Text>)]
    pub owner_name: Option<String>,
}
