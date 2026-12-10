//! HTTP surface for goals alerts and the weekly digest (#3217).
//!
//! * `GET    /api/goals/alert-rules` — the branch rule set (defaults seeded).
//! * `PUT    /api/goals/alert-rules` — upsert a rule (admin only).
//! * `DELETE /api/goals/alert-rules/:id` — delete a rule (admin only).
//! * `GET    /api/goals/alerts` — list open/acked/resolved alerts.
//! * `POST   /api/goals/alerts/:id/ack` — acknowledge one alert.
//! * `POST   /api/goals/alerts/evaluate` — run the pass now (admin only).
//! * `GET    /api/goals/digest` — objectives at risk, overdue check-ins, new
//!   alerts in one JSON payload (no e-mail side effect).

use super::alerts_digest::load_digest;
use super::alerts_eval::evaluate_branch;
use super::alerts_store::{
    ack_alert, bot_for_branch_ids, delete_rule, list_alerts, list_rules, mark_in_app_delivered,
    upsert_rule,
};
use super::alerts_types::*;
use super::*;

#[derive(Debug, Clone, Deserialize, Default)]
pub struct DigestQuery {
    pub days: Option<i64>,
}

pub async fn list_alert_rules(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
) -> Result<Json<Vec<AlertRule>>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let rules = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        list_rules(&mut conn, org_id, branch_id)
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    Ok(Json(rules))
}

pub async fn upsert_alert_rule(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Json(request): Json<UpsertAlertRuleRequest>,
) -> Result<Json<AlertRule>, GoalsError> {
    if !user.is_admin() {
        return Err(GoalsError::Forbidden(
            "alert_rules_require_admin".to_string(),
        ));
    }
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let actor_id = user.user_id;
    let rule = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        upsert_rule(&mut conn, org_id, branch_id, actor_id, &request)
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    Ok(Json(rule))
}

pub async fn delete_alert_rule(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(rule_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, GoalsError> {
    if !user.is_admin() {
        return Err(GoalsError::Forbidden(
            "alert_rules_require_admin".to_string(),
        ));
    }
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let deleted = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        delete_rule(&mut conn, org_id, branch_id, rule_id)
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    if !deleted {
        return Err(GoalsError::NotFound("alert_rule_not_found".to_string()));
    }
    Ok(Json(serde_json::json!({ "deleted": true })))
}

pub async fn list_goal_alerts(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    Query(query): Query<AlertListQuery>,
) -> Result<Json<Vec<GoalAlert>>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let alerts = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        list_alerts(&mut conn, org_id, branch_id, &query)
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    Ok(Json(alerts))
}

/// Marks every live alert as shown in the Goals in-app list/badge. The alert
/// stays open; only the "new" badge clears. Any authenticated caller may mark
/// their branch's list because delivery is a per-view fact, not a rule change.
pub async fn mark_alerts_in_app_delivered(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
) -> Result<Json<serde_json::Value>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let now = Utc::now();
    let marked = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        mark_in_app_delivered(&mut conn, org_id, branch_id, now)
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    Ok(Json(serde_json::json!({ "marked": marked })))
}

pub async fn ack_goal_alert(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(alert_id): Path<Uuid>,
) -> Result<Json<GoalAlert>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let actor_id = user.user_id;
    let alert = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        ack_alert(&mut conn, org_id, branch_id, alert_id, actor_id)
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    Ok(Json(alert))
}

/// Runs the evaluation pass now. Admin-only: the pass writes alert rows for
/// the whole branch.
pub async fn evaluate_goal_alerts(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
) -> Result<Json<EvaluationSummary>, GoalsError> {
    if !user.is_admin() {
        return Err(GoalsError::Forbidden(
            "alert_evaluation_requires_admin".to_string(),
        ));
    }
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let summary = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let bot_id = bot_for_branch_ids(&mut conn, branch_id);
        evaluate_branch(&mut conn, org_id, bot_id, branch_id, Utc::now())
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    Ok(Json(summary))
}

pub async fn goals_digest(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    Query(query): Query<DigestQuery>,
) -> Result<Json<GoalsDigest>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let window_days = query.days.unwrap_or(7).clamp(1, 90);
    let digest = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        load_digest(&mut conn, org_id, branch_id, window_days, Utc::now())
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    Ok(Json(digest))
}
