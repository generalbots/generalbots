//! Wire and storage types for goals alerts (#3217).
//!
//! Records mirror the two `okr_*` tables; the serializable DTOs are what the
//! API returns. Every string that crosses the wire is a stable machine value
//! (`rule_kind`, `scope`, `state`, `code`, `severity`), never prose.

use super::*;

#[derive(Debug, Clone, Queryable, Selectable, Insertable, AsChangeset)]
#[diesel(table_name = okr_alert_rules)]
pub struct AlertRuleRecord {
    pub id: Uuid,
    pub org_id: Uuid,
    pub bot_id: Uuid,
    pub branch_id: Uuid,
    pub objective_id: Option<Uuid>,
    pub key_result_id: Option<Uuid>,
    pub scope: String,
    pub rule_kind: String,
    pub threshold_days: Option<i32>,
    pub channel: String,
    pub enabled: bool,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Queryable, Selectable, Insertable, AsChangeset)]
#[diesel(table_name = okr_alerts)]
pub struct AlertRecord {
    pub id: Uuid,
    pub org_id: Uuid,
    pub bot_id: Uuid,
    pub branch_id: Uuid,
    pub rule_id: Option<Uuid>,
    pub rule_kind: String,
    pub scope: String,
    pub objective_id: Option<Uuid>,
    pub key_result_id: Option<Uuid>,
    pub owner_id: Option<Uuid>,
    pub severity: String,
    pub code: String,
    pub state: String,
    pub payload: serde_json::Value,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub acked_at: Option<DateTime<Utc>>,
    pub acked_by: Option<Uuid>,
    pub resolved_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AlertRule {
    pub id: Uuid,
    pub objective_id: Option<Uuid>,
    pub key_result_id: Option<Uuid>,
    pub scope: String,
    pub rule_kind: String,
    pub threshold_days: Option<i32>,
    pub channel: String,
    pub enabled: bool,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl From<AlertRuleRecord> for AlertRule {
    fn from(record: AlertRuleRecord) -> Self {
        Self {
            id: record.id,
            objective_id: record.objective_id,
            key_result_id: record.key_result_id,
            scope: record.scope,
            rule_kind: record.rule_kind,
            threshold_days: record.threshold_days,
            channel: record.channel,
            enabled: record.enabled,
            created_by: record.created_by,
            created_at: record.created_at,
            updated_at: record.updated_at,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct GoalAlert {
    pub id: Uuid,
    pub rule_id: Option<Uuid>,
    pub rule_kind: String,
    pub scope: String,
    pub objective_id: Option<Uuid>,
    pub key_result_id: Option<Uuid>,
    pub owner_id: Option<Uuid>,
    pub severity: String,
    pub code: String,
    pub state: String,
    pub payload: serde_json::Value,
    /// Joined for the in-app list; absent on the digest read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub objective_title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key_result_title: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub acked_at: Option<DateTime<Utc>>,
    pub acked_by: Option<Uuid>,
    pub resolved_at: Option<DateTime<Utc>>,
}

impl From<AlertRecord> for GoalAlert {
    fn from(record: AlertRecord) -> Self {
        Self {
            id: record.id,
            rule_id: record.rule_id,
            rule_kind: record.rule_kind,
            scope: record.scope,
            objective_id: record.objective_id,
            key_result_id: record.key_result_id,
            owner_id: record.owner_id,
            severity: record.severity,
            code: record.code,
            state: record.state,
            payload: record.payload,
            objective_title: None,
            key_result_title: None,
            created_at: record.created_at,
            updated_at: record.updated_at,
            acked_at: record.acked_at,
            acked_by: record.acked_by,
            resolved_at: record.resolved_at,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct AlertListQuery {
    pub state: Option<String>,
    pub rule_kind: Option<String>,
    pub scope: Option<String>,
    pub key_result_id: Option<Uuid>,
    pub objective_id: Option<Uuid>,
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpsertAlertRuleRequest {
    /// Absent creates a rule; present updates that rule in place.
    #[serde(default)]
    pub id: Option<Uuid>,
    pub rule_kind: String,
    #[serde(default)]
    pub scope: Option<String>,
    #[serde(default)]
    pub objective_id: Option<Uuid>,
    #[serde(default)]
    pub key_result_id: Option<Uuid>,
    #[serde(default)]
    pub threshold_days: Option<i32>,
    #[serde(default)]
    pub channel: Option<String>,
    #[serde(default)]
    pub enabled: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EvaluationSummary {
    pub branch_id: Uuid,
    pub rules: usize,
    pub inserted: usize,
    pub resolved: usize,
    pub open_alerts: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DigestObjective {
    pub id: Uuid,
    pub title: String,
    pub status: String,
    pub progress_percent: f32,
    pub owner_id: Uuid,
    pub period_end: Option<NaiveDate>,
    pub href: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DigestCheckIn {
    pub key_result_id: Uuid,
    pub key_result_title: String,
    pub objective_id: Uuid,
    pub owner_id: Uuid,
    pub days_since_check_in: i64,
    pub href: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct GoalsDigest {
    pub generated_at: DateTime<Utc>,
    pub window_days: i64,
    pub objectives_total: i64,
    pub objectives_at_risk: Vec<DigestObjective>,
    pub overdue_check_ins: Vec<DigestCheckIn>,
    pub new_alerts: Vec<GoalAlert>,
    pub new_alert_count: i64,
    pub alerts_by_severity: std::collections::BTreeMap<String, i64>,
}

/// Minimal view of an objective the evaluator needs; keeps the alert pass from
/// loading whole records it never touches.
#[derive(Debug, Clone, Queryable)]
pub struct ObjectiveScope {
    pub id: Uuid,
    pub owner_id: Uuid,
    pub title: String,
    pub status: String,
    pub progress: BigDecimal,
    pub period_start: Option<NaiveDate>,
    pub period_end: Option<NaiveDate>,
}

/// Minimal view of a key result the evaluator needs.
#[derive(Debug, Clone, Queryable)]
pub struct KeyResultScope {
    pub id: Uuid,
    pub objective_id: Uuid,
    pub owner_id: Uuid,
    pub title: String,
    pub status: String,
    pub start_value: BigDecimal,
    pub target_value: BigDecimal,
    pub current_value: BigDecimal,
    pub due_date: Option<NaiveDate>,
    pub created_at: DateTime<Utc>,
}
