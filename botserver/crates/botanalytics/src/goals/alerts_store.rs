//! Rule and alert storage for goals (#3217).
//!
//! Every query is scoped by `org_id` + `branch_id`. The default rule set is
//! seeded lazily per branch, so a fresh goals install alerts without any
//! configuration while an admin can still replace every rule through the API.

use super::alerts::{
    scope_ok, AlertChannel, AlertRuleKind, AlertScope, AlertState, ALERT_RULE_KINDS,
};
use super::alerts_types::*;
use super::*;

/// Branch-wide default key-result rules plus the objective equivalents.
fn default_rule_set() -> Vec<(AlertRuleKind, AlertScope)> {
    let mut rules: Vec<(AlertRuleKind, AlertScope)> = ALERT_RULE_KINDS
        .into_iter()
        .map(|kind| (kind, AlertScope::KeyResult))
        .collect();
    for kind in [
        AlertRuleKind::AtRisk,
        AlertRuleKind::OffTrack,
        AlertRuleKind::DueSoon,
    ] {
        rules.push((kind, AlertScope::Objective));
    }
    rules
}

/// Idempotently creates the default rules for a branch. The unique scope index
/// makes a concurrent pass harmless.
pub(crate) fn seed_default_rules(
    conn: &mut PgConnection,
    org_id: Uuid,
    bot_id: Uuid,
    branch_id: Uuid,
) -> Result<(), GoalsError> {
    let now = Utc::now();
    for (kind, scope) in default_rule_set() {
        let record = AlertRuleRecord {
            id: Uuid::new_v4(),
            org_id,
            bot_id,
            branch_id,
            objective_id: None,
            key_result_id: None,
            scope: scope.as_str().to_string(),
            rule_kind: kind.as_str().to_string(),
            threshold_days: kind.default_threshold_days(),
            channel: AlertChannel::InApp.as_str().to_string(),
            enabled: true,
            created_by: None,
            created_at: now,
            updated_at: now,
        };
        diesel::insert_into(okr_alert_rules::table)
            .values(&record)
            .on_conflict_do_nothing()
            .execute(conn)
            .map_err(|error| GoalsError::Database(error.to_string()))?;
    }
    Ok(())
}

pub(crate) fn load_enabled_rules(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
) -> Result<Vec<AlertRuleRecord>, GoalsError> {
    okr_alert_rules::table
        .filter(okr_alert_rules::org_id.eq(org_id))
        .filter(okr_alert_rules::branch_id.eq(branch_id))
        .filter(okr_alert_rules::enabled.eq(true))
        .order(okr_alert_rules::created_at.asc())
        .load::<AlertRuleRecord>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(crate) fn list_rules(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
) -> Result<Vec<AlertRule>, GoalsError> {
    let bot_id = bot_for_branch_ids(conn, branch_id);
    seed_default_rules(conn, org_id, bot_id, branch_id)?;
    let mut rules = okr_alert_rules::table
        .filter(okr_alert_rules::org_id.eq(org_id))
        .filter(okr_alert_rules::branch_id.eq(branch_id))
        .load::<AlertRuleRecord>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    rules.sort_by_key(|rule| (rule.scope.clone(), rule.rule_kind.clone()));
    Ok(rules.into_iter().map(AlertRule::from).collect())
}

/// Resolves the branch bot id (`Uuid::nil()` when the branch has none yet).
pub(crate) fn bot_for_branch_ids(conn: &mut PgConnection, branch_id: Uuid) -> Uuid {
    botschema::bots::table
        .filter(botschema::bots::branch_id.eq(branch_id))
        .order((
            botschema::bots::is_default.desc(),
            botschema::bots::created_at.asc(),
        ))
        .select(botschema::bots::id)
        .first::<Uuid>(conn)
        .unwrap_or(Uuid::nil())
}

/// Resolves and validates an upsert body into a stored rule.
pub(crate) fn upsert_rule(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    actor_id: Uuid,
    request: &UpsertAlertRuleRequest,
) -> Result<AlertRule, GoalsError> {
    let kind = AlertRuleKind::parse(&request.rule_kind)
        .ok_or_else(|| GoalsError::Validation("unknown_rule_kind".to_string()))?;
    let scope = match request.scope.as_deref() {
        Some(raw) => AlertScope::parse(raw)
            .ok_or_else(|| GoalsError::Validation("unknown_alert_scope".to_string()))?,
        None if request.key_result_id.is_some() => AlertScope::KeyResult,
        None if request.objective_id.is_some() => AlertScope::Objective,
        None => AlertScope::KeyResult,
    };
    if !kind.applies_to(scope) {
        return Err(GoalsError::Validation(
            "rule_kind_not_supported_for_scope".to_string(),
        ));
    }
    if request.objective_id.is_some() && request.key_result_id.is_some() {
        return Err(GoalsError::Validation(
            "rule_targets_one_subject".to_string(),
        ));
    }
    let channel = match request.channel.as_deref() {
        Some(raw) => AlertChannel::parse(raw)
            .ok_or_else(|| GoalsError::Validation("unknown_alert_channel".to_string()))?,
        None => AlertChannel::InApp,
    };
    let threshold = request.threshold_days.or(kind.default_threshold_days());
    if let Some(days) = threshold {
        if !(1..=365).contains(&days) {
            return Err(GoalsError::Validation(
                "threshold_days_out_of_range".to_string(),
            ));
        }
    }
    if let Some(objective_id) = request.objective_id {
        let found = okr_objectives::table
            .filter(okr_objectives::id.eq(objective_id))
            .filter(okr_objectives::org_id.eq(org_id))
            .filter(okr_objectives::branch_id.eq(branch_id))
            .count()
            .get_result::<i64>(conn)
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        if found == 0 {
            return Err(GoalsError::NotFound("objective_not_found".to_string()));
        }
    }
    if let Some(key_result_id) = request.key_result_id {
        let found = okr_key_results::table
            .filter(okr_key_results::id.eq(key_result_id))
            .filter(okr_key_results::org_id.eq(org_id))
            .filter(okr_key_results::branch_id.eq(branch_id))
            .count()
            .get_result::<i64>(conn)
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        if found == 0 {
            return Err(GoalsError::NotFound("key_result_not_found".to_string()));
        }
    }

    let existing = okr_alert_rules::table
        .filter(okr_alert_rules::org_id.eq(org_id))
        .filter(okr_alert_rules::branch_id.eq(branch_id))
        .filter(okr_alert_rules::scope.eq(scope.as_str()))
        .filter(okr_alert_rules::rule_kind.eq(kind.as_str()))
        .filter(okr_alert_rules::objective_id.eq(request.objective_id))
        .filter(okr_alert_rules::key_result_id.eq(request.key_result_id))
        .select(okr_alert_rules::id)
        .first::<Uuid>(conn)
        .optional()
        .map_err(|error| GoalsError::Database(error.to_string()))?;

    let now = Utc::now();
    let record = AlertRuleRecord {
        id: existing.unwrap_or_else(|| request.id.unwrap_or_else(Uuid::new_v4)),
        org_id,
        bot_id: bot_for_branch_ids(conn, branch_id),
        branch_id,
        objective_id: request.objective_id,
        key_result_id: request.key_result_id,
        scope: scope.as_str().to_string(),
        rule_kind: kind.as_str().to_string(),
        threshold_days: threshold,
        channel: channel.as_str().to_string(),
        enabled: request.enabled.unwrap_or(true),
        created_by: Some(actor_id),
        created_at: now,
        updated_at: now,
    };
    match existing {
        Some(id) => {
            diesel::update(okr_alert_rules::table.find(id))
                .set((
                    okr_alert_rules::threshold_days.eq(record.threshold_days),
                    okr_alert_rules::channel.eq(&record.channel),
                    okr_alert_rules::enabled.eq(record.enabled),
                    okr_alert_rules::updated_at.eq(now),
                ))
                .execute(conn)
                .map_err(|error| GoalsError::Database(error.to_string()))?;
        }
        None => {
            diesel::insert_into(okr_alert_rules::table)
                .values(&record)
                .execute(conn)
                .map_err(|error| GoalsError::Database(error.to_string()))?;
        }
    }
    let stored = okr_alert_rules::table
        .find(record.id)
        .first::<AlertRuleRecord>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    Ok(AlertRule::from(stored))
}

pub(crate) fn delete_rule(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    rule_id: Uuid,
) -> Result<bool, GoalsError> {
    let deleted = diesel::delete(
        okr_alert_rules::table
            .filter(okr_alert_rules::id.eq(rule_id))
            .filter(okr_alert_rules::org_id.eq(org_id))
            .filter(okr_alert_rules::branch_id.eq(branch_id)),
    )
    .execute(conn)
    .map_err(|error| GoalsError::Database(error.to_string()))?;
    Ok(deleted > 0)
}

pub(crate) fn list_alerts(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    query: &AlertListQuery,
) -> Result<Vec<GoalAlert>, GoalsError> {
    let mut statement = okr_alerts::table
        .filter(okr_alerts::org_id.eq(org_id))
        .filter(okr_alerts::branch_id.eq(branch_id))
        .into_boxed();
    if let Some(state) = query.state.as_deref().and_then(AlertState::parse) {
        statement = statement.filter(okr_alerts::state.eq(state.as_str()));
    }
    if let Some(rule_kind) = query.rule_kind.as_deref().and_then(AlertRuleKind::parse) {
        statement = statement.filter(okr_alerts::rule_kind.eq(rule_kind.as_str()));
    }
    if let Some(scope) = query.scope.as_deref().and_then(AlertScope::parse) {
        statement = statement.filter(okr_alerts::scope.eq(scope.as_str()));
    }
    if let Some(key_result_id) = query.key_result_id {
        statement = statement.filter(okr_alerts::key_result_id.eq(key_result_id));
    }
    if let Some(objective_id) = query.objective_id {
        statement = statement.filter(okr_alerts::objective_id.eq(objective_id));
    }
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let rows = statement
        .order(okr_alerts::created_at.desc())
        .limit(limit)
        .load::<AlertRecord>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    Ok(rows
        .into_iter()
        .filter(|row| scope_ok(row.org_id, row.branch_id, org_id, branch_id))
        .map(GoalAlert::from)
        .collect())
}

/// Acknowledges an open alert. Acknowledged alerts stay live — they keep
/// deduplicating — until the condition clears and they are resolved.
pub(crate) fn ack_alert(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    alert_id: Uuid,
    actor_id: Uuid,
) -> Result<GoalAlert, GoalsError> {
    let row = okr_alerts::table
        .filter(okr_alerts::id.eq(alert_id))
        .filter(okr_alerts::org_id.eq(org_id))
        .filter(okr_alerts::branch_id.eq(branch_id))
        .first::<AlertRecord>(conn)
        .optional()
        .map_err(|error| GoalsError::Database(error.to_string()))?
        .ok_or_else(|| GoalsError::NotFound("alert_not_found".to_string()))?;
    if row.state == AlertState::Resolved.as_str() {
        return Err(GoalsError::Validation("alert_already_resolved".to_string()));
    }
    if row.state == AlertState::Open.as_str() {
        let now = Utc::now();
        diesel::update(okr_alerts::table.find(alert_id))
            .set((
                okr_alerts::state.eq(AlertState::Acked.as_str()),
                okr_alerts::acked_at.eq(Some(now)),
                okr_alerts::acked_by.eq(Some(actor_id)),
                okr_alerts::updated_at.eq(now),
            ))
            .execute(conn)
            .map_err(|error| GoalsError::Database(error.to_string()))?;
    }
    let stored = okr_alerts::table
        .find(alert_id)
        .first::<AlertRecord>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    Ok(GoalAlert::from(stored))
}

/// Clears check-in nudges the moment a check-in lands, without waiting for the
/// next evaluation pass.
pub(crate) fn clear_check_in_alerts(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    key_result_id: Uuid,
    now: DateTime<Utc>,
) -> Result<usize, GoalsError> {
    diesel::update(
        okr_alerts::table
            .filter(okr_alerts::org_id.eq(org_id))
            .filter(okr_alerts::branch_id.eq(branch_id))
            .filter(okr_alerts::key_result_id.eq(key_result_id))
            .filter(okr_alerts::rule_kind.eq(AlertRuleKind::CheckInOverdue.as_str()))
            .filter(okr_alerts::state.ne(AlertState::Resolved.as_str())),
    )
    .set((
        okr_alerts::state.eq(AlertState::Resolved.as_str()),
        okr_alerts::resolved_at.eq(Some(now)),
        okr_alerts::updated_at.eq(now),
    ))
    .execute(conn)
    .map_err(|error| GoalsError::Database(error.to_string()))
}
