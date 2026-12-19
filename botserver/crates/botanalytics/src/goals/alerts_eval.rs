//! Alert evaluation pass (#3217).
//!
//! One pass loads the branch's rules, objectives, key results and last
//! check-ins, derives a signal per (rule, subject) and applies the dedup state
//! machine. It runs:
//!
//! * after a key-result write, a check-in or a "Sync now" refresh;
//! * from `POST /api/goals/alerts/evaluate` (admin-only, used by UAT);
//! * from the background loop `spawn_alert_pass` (every 15 minutes).

use std::collections::{HashMap, HashSet};

use super::alerts::{
    key_result_signal, objective_signal, AlertRuleKind, AlertScope, AlertState, KeyResultSignal,
    ObjectiveSignal,
};
use super::alerts_apply::{apply_signal, PendingSignal, Target};
use super::alerts_store::{bot_for_branch_ids, load_enabled_rules};
use super::alerts_types::*;
use super::*;

pub(crate) fn load_objectives(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
) -> Result<Vec<ObjectiveScope>, GoalsError> {
    okr_objectives::table
        .filter(okr_objectives::org_id.eq(org_id))
        .filter(okr_objectives::branch_id.eq(branch_id))
        .filter(okr_objectives::archived_at.is_null())
        .select((
            okr_objectives::id,
            okr_objectives::owner_id,
            okr_objectives::title,
            okr_objectives::status,
            okr_objectives::progress,
            okr_objectives::period_start,
            okr_objectives::period_end,
        ))
        .load::<ObjectiveScope>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(crate) fn load_key_results(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
) -> Result<Vec<KeyResultScope>, GoalsError> {
    okr_key_results::table
        .filter(okr_key_results::org_id.eq(org_id))
        .filter(okr_key_results::branch_id.eq(branch_id))
        .select((
            okr_key_results::id,
            okr_key_results::objective_id,
            okr_key_results::owner_id,
            okr_key_results::title,
            okr_key_results::status,
            okr_key_results::start_value,
            okr_key_results::target_value,
            okr_key_results::current_value,
            okr_key_results::due_date,
            okr_key_results::created_at,
        ))
        .load::<KeyResultScope>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))
}

/// Latest check-in per key result (date only — the signal compares days).
pub(crate) fn load_last_check_ins(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
) -> Result<HashMap<Uuid, NaiveDate>, GoalsError> {
    let rows = okr_checkins::table
        .filter(okr_checkins::org_id.eq(org_id))
        .filter(okr_checkins::branch_id.eq(branch_id))
        .group_by(okr_checkins::key_result_id)
        .select((
            okr_checkins::key_result_id,
            diesel::dsl::max(okr_checkins::created_at),
        ))
        .load::<(Uuid, Option<DateTime<Utc>>)>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    Ok(rows
        .into_iter()
        .filter_map(|(key_result_id, at)| at.map(|at| (key_result_id, at.date_naive())))
        .collect())
}

fn rule_covers_key_result(rule: &AlertRuleRecord, key_result: &KeyResultScope) -> bool {
    rule.key_result_id
        .map(|id| id == key_result.id)
        .unwrap_or(true)
        && rule
            .objective_id
            .map(|id| id == key_result.objective_id)
            .unwrap_or(true)
}

fn rule_covers_objective(rule: &AlertRuleRecord, objective: &ObjectiveScope) -> bool {
    rule.key_result_id.is_none()
        && rule
            .objective_id
            .map(|id| id == objective.id)
            .unwrap_or(true)
}

/// Everything one rule needs to evaluate against a branch snapshot.
struct RuleContext<'a> {
    rule: &'a AlertRuleRecord,
    kind: AlertRuleKind,
    scope: AlertScope,
    objectives: &'a [ObjectiveScope],
    key_results: &'a [KeyResultScope],
    last_check_ins: &'a HashMap<Uuid, NaiveDate>,
}

fn evaluate_rule(
    conn: &mut PgConnection,
    context: &RuleContext<'_>,
    now: DateTime<Utc>,
    summary: &mut EvaluationSummary,
) -> Result<(), GoalsError> {
    let RuleContext {
        rule,
        kind,
        scope,
        objectives,
        key_results,
        last_check_ins,
    } = context;
    let today = now.date_naive();
    match scope {
        AlertScope::KeyResult => {
            for key_result in key_results
                .iter()
                .filter(|key_result| rule_covers_key_result(rule, key_result))
            {
                let objective = objectives
                    .iter()
                    .find(|objective| objective.id == key_result.objective_id);
                let (active, payload) = key_result_signal(&KeyResultSignal {
                    rule: *kind,
                    threshold_days: rule.threshold_days,
                    today,
                    status: &key_result.status,
                    start_value: key_result.start_value.to_f64().unwrap_or(0.0),
                    target_value: key_result.target_value.to_f64().unwrap_or(0.0),
                    current_value: key_result.current_value.to_f64().unwrap_or(0.0),
                    due_date: key_result.due_date,
                    period_start: objective.and_then(|objective| objective.period_start),
                    period_end: objective.and_then(|objective| objective.period_end),
                    last_check_in: last_check_ins.get(&key_result.id).copied(),
                    created_on: key_result.created_at.date_naive(),
                });
                let target = Target {
                    scope: *scope,
                    objective_id: Some(key_result.objective_id),
                    key_result_id: Some(key_result.id),
                    owner_id: Some(key_result.owner_id),
                };
                apply_signal(
                    conn,
                    PendingSignal {
                        rule: (*rule).clone(),
                        kind: *kind,
                        target,
                        active,
                        payload,
                    },
                    now,
                    summary,
                )?;
            }
            Ok(())
        }
        AlertScope::Objective => {
            for objective in objectives
                .iter()
                .filter(|objective| rule_covers_objective(rule, objective))
            {
                let Some((active, payload)) = objective_signal(&ObjectiveSignal {
                    rule: *kind,
                    threshold_days: rule.threshold_days,
                    today,
                    status: &objective.status,
                    progress_percent: objective.progress.to_f32().unwrap_or(0.0) * 100.0,
                    period_end: objective.period_end,
                }) else {
                    continue;
                };
                let target = Target {
                    scope: *scope,
                    objective_id: Some(objective.id),
                    key_result_id: None,
                    owner_id: Some(objective.owner_id),
                };
                apply_signal(
                    conn,
                    PendingSignal {
                        rule: (*rule).clone(),
                        kind: *kind,
                        target,
                        active,
                        payload,
                    },
                    now,
                    summary,
                )?;
            }
            Ok(())
        }
    }
}

fn open_alert_count(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
) -> Result<i64, GoalsError> {
    okr_alerts::table
        .filter(okr_alerts::org_id.eq(org_id))
        .filter(okr_alerts::branch_id.eq(branch_id))
        .filter(okr_alerts::state.eq(AlertState::Open.as_str()))
        .count()
        .get_result::<i64>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))
}

/// Evaluates every enabled rule of one branch and returns what changed.
pub(crate) fn evaluate_branch(
    conn: &mut PgConnection,
    org_id: Uuid,
    bot_id: Uuid,
    branch_id: Uuid,
    now: DateTime<Utc>,
) -> Result<EvaluationSummary, GoalsError> {
    super::alerts_store::seed_default_rules(conn, org_id, bot_id, branch_id)?;
    let rules = load_enabled_rules(conn, org_id, branch_id)?;
    let objectives = load_objectives(conn, org_id, branch_id)?;
    let active_objectives: HashSet<Uuid> = objectives.iter().map(|objective| objective.id).collect();
    let key_results: Vec<KeyResultScope> = load_key_results(conn, org_id, branch_id)?
        .into_iter()
        .filter(|key_result| active_objectives.contains(&key_result.objective_id))
        .collect();
    let last_check_ins = load_last_check_ins(conn, org_id, branch_id)?;
    let mut summary = EvaluationSummary {
        branch_id,
        rules: rules.len(),
        inserted: 0,
        resolved: 0,
        open_alerts: 0,
    };
    for rule in &rules {
        let Some(kind) = AlertRuleKind::parse(&rule.rule_kind) else {
            continue;
        };
        let Some(scope) = AlertScope::parse(&rule.scope) else {
            continue;
        };
        if !kind.applies_to(scope) {
            continue;
        }
        evaluate_rule(
            conn,
            &RuleContext {
                rule,
                kind,
                scope,
                objectives: &objectives,
                key_results: &key_results,
                last_check_ins: &last_check_ins,
            },
            now,
            &mut summary,
        )?;
    }
    summary.open_alerts = open_alert_count(conn, org_id, branch_id)?;
    Ok(summary)
}

/// Evaluates only the rules covering one key result (write / refresh hook).
pub(crate) fn evaluate_key_result(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    key_result_id: Uuid,
    now: DateTime<Utc>,
) -> Result<EvaluationSummary, GoalsError> {
    let bot_id = bot_for_branch_ids(conn, branch_id);
    super::alerts_store::seed_default_rules(conn, org_id, bot_id, branch_id)?;
    let objectives = load_objectives(conn, org_id, branch_id)?;
    let key_results = load_key_results(conn, org_id, branch_id)?;
    let Some(key_result) = key_results
        .iter()
        .find(|key_result| key_result.id == key_result_id)
    else {
        return Err(GoalsError::NotFound("key_result_not_found".to_string()));
    };
    let last_check_ins = load_last_check_ins(conn, org_id, branch_id)?;
    let rules = load_enabled_rules(conn, org_id, branch_id)?;
    let mut summary = EvaluationSummary {
        branch_id,
        rules: 0,
        inserted: 0,
        resolved: 0,
        open_alerts: 0,
    };
    for rule in &rules {
        let Some(kind) = AlertRuleKind::parse(&rule.rule_kind) else {
            continue;
        };
        let Some(scope) = AlertScope::parse(&rule.scope) else {
            continue;
        };
        if scope != AlertScope::KeyResult || !kind.applies_to(scope) {
            continue;
        }
        if !rule_covers_key_result(rule, key_result) {
            continue;
        }
        summary.rules += 1;
        let single = std::slice::from_ref(key_result);
        evaluate_rule(
            conn,
            &RuleContext {
                rule,
                kind,
                scope,
                objectives: &objectives,
                key_results: single,
                last_check_ins: &last_check_ins,
            },
            now,
            &mut summary,
        )?;
    }
    summary.open_alerts = open_alert_count(conn, org_id, branch_id)?;
    Ok(summary)
}

/// Best-effort hook used by write handlers: a failure is logged, never turned
/// into a failed mutation.
pub(crate) fn evaluate_key_result_best_effort(
    pool: &DbPool,
    org_id: Uuid,
    branch_id: Uuid,
    key_result_id: Uuid,
) {
    let Ok(mut conn) = pool.get() else {
        log::warn!("alert evaluation skipped: no database connection");
        return;
    };
    if let Err(error) = evaluate_key_result(&mut conn, org_id, branch_id, key_result_id, Utc::now())
    {
        log::warn!("alert evaluation for key result {key_result_id} failed: {error}");
    }
}
