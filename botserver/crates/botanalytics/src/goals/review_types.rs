//! Wire and SQL row types of the weekly review (#3374, #4220, #4221).

use super::*;
use chrono::{DateTime, NaiveDate};
use diesel::sql_types::{Bool, Date, Double, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use serde::Deserialize;

/// Query of `GET /api/goals/review`. `cursor` is opaque to the client and
/// addresses the next page of the ranked actionable set; `limit` is bounded.
#[derive(Debug, Deserialize)]
pub struct ReviewQuery {
    pub period: Option<String>,
    pub owner: Option<Uuid>,
    pub team: Option<Uuid>,
    pub cursor: Option<String>,
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct ReviewFilters {
    pub period: Option<String>,
    pub owner: Option<Uuid>,
    pub team: Option<Uuid>,
}

impl ReviewFilters {
    pub(crate) fn from_query(query: &ReviewQuery) -> Self {
        Self {
            period: query
                .period
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string),
            owner: query.owner,
            team: query.team,
        }
    }
}

#[derive(Debug, diesel::QueryableByName)]
pub(crate) struct ReviewRow {
    #[diesel(sql_type = SqlUuid)]
    pub(crate) objective_id: Uuid,
    #[diesel(sql_type = Text)]
    pub(crate) objective_title: String,
    #[diesel(sql_type = Text)]
    pub(crate) period: String,
    #[diesel(sql_type = Text)]
    pub(crate) level: String,
    #[diesel(sql_type = Text)]
    pub(crate) visibility: String,
    #[diesel(sql_type = SqlUuid)]
    pub(crate) objective_owner: Uuid,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub(crate) department_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub(crate) team_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<Text>)]
    pub(crate) team_name: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    pub(crate) department_name: Option<String>,
    #[diesel(sql_type = Text)]
    pub(crate) objective_status: String,
    #[diesel(sql_type = SqlUuid)]
    pub(crate) key_result_id: Uuid,
    #[diesel(sql_type = Text)]
    pub(crate) key_result_title: String,
    #[diesel(sql_type = SqlUuid)]
    pub(crate) key_result_owner: Uuid,
    #[diesel(sql_type = Nullable<Text>)]
    pub(crate) owner_name: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    pub(crate) unit: Option<String>,
    #[diesel(sql_type = Double)]
    pub(crate) baseline: f64,
    #[diesel(sql_type = Double)]
    pub(crate) current: f64,
    #[diesel(sql_type = Double)]
    pub(crate) target: f64,
    #[diesel(sql_type = Text)]
    pub(crate) kr_status: String,
    #[diesel(sql_type = Nullable<Date>)]
    pub(crate) due_date: Option<NaiveDate>,
    #[diesel(sql_type = Nullable<Date>)]
    pub(crate) period_start: Option<NaiveDate>,
    #[diesel(sql_type = Nullable<Date>)]
    pub(crate) period_end: Option<NaiveDate>,
    #[diesel(sql_type = Timestamptz)]
    pub(crate) kr_created_at: DateTime<Utc>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub(crate) last_evidence_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Text>)]
    pub(crate) last_evidence_source: Option<String>,
    #[diesel(sql_type = Nullable<Double>)]
    pub(crate) last_value: Option<f64>,
    #[diesel(sql_type = Nullable<Double>)]
    pub(crate) previous_value: Option<f64>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub(crate) previous_evidence_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Text>)]
    pub(crate) run_id: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    pub(crate) run_status: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    pub(crate) run_reason: Option<String>,
    #[diesel(sql_type = Nullable<Bool>)]
    pub(crate) auto_check_in: Option<bool>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub(crate) last_run_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub(crate) next_checkpoint_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub(crate) task_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<Text>)]
    pub(crate) task_title: Option<String>,
}

/// One review line. `categories` and `reasons` carry the same machine tokens;
/// the client localizes labels and the result appears exactly once with every
/// applicable reason.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ReviewItem {
    pub objective_id: Uuid,
    pub objective_title: String,
    pub key_result_id: Uuid,
    pub key_result_title: String,
    pub period: String,
    pub level: String,
    pub owner_id: Uuid,
    pub owner_name: Option<String>,
    pub unit: Option<String>,
    pub department_id: Option<Uuid>,
    pub team_id: Option<Uuid>,
    pub team_name: Option<String>,
    pub department_name: Option<String>,
    pub baseline: f64,
    pub current: f64,
    pub target: f64,
    pub trend: Option<f64>,
    pub key_result_created_at: DateTime<Utc>,
    pub last_evidence_at: Option<DateTime<Utc>>,
    pub last_evidence_source: Option<String>,
    pub previous_evidence_at: Option<DateTime<Utc>>,
    pub due_date: Option<NaiveDate>,
    pub days_overdue: Option<i64>,
    pub evidence_age_days: i64,
    pub has_data: bool,
    pub categories: Vec<&'static str>,
    pub reasons: Vec<&'static str>,
    pub next_action: &'static str,
    pub next_run_at: Option<DateTime<Utc>>,
    pub run_id: Option<String>,
    pub run_status: Option<String>,
    pub run_reason: Option<String>,
    pub task_id: Option<Uuid>,
    pub task_title: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct FilterOption {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct ReviewFilterOptions {
    pub periods: Vec<String>,
    pub owners: Vec<FilterOption>,
    pub teams: Vec<FilterOption>,
}

#[derive(Debug, Clone)]
pub(crate) struct ReviewSnapshot {
    pub(crate) items: Vec<ReviewItem>,
    pub(crate) counts: std::collections::BTreeMap<String, i64>,
    pub(crate) filter_options: ReviewFilterOptions,
    pub(crate) authorized_total: i64,
    pub(crate) truncated: bool,
    pub(crate) threshold_days: i64,
    pub(crate) generated_at: DateTime<Utc>,
}
