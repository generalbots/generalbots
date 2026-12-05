//! Alert row application for goals (#3217).
//!
//! `apply_signal` turns one (rule, subject, signal) into at most one write:
//! insert a crossing, resolve every live row when the condition clears, or do
//! nothing while a live row already covers the same condition.

use super::alerts::{decide, AlertAction, AlertRuleKind, AlertScope, AlertState};
use super::alerts_types::{AlertRecord, AlertRuleRecord, EvaluationSummary};
use super::*;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Target {
    pub scope: AlertScope,
    pub objective_id: Option<Uuid>,
    pub key_result_id: Option<Uuid>,
    pub owner_id: Option<Uuid>,
}

/// One evaluated (rule, subject) pair waiting to be applied.
pub(crate) struct PendingSignal {
    pub rule: AlertRuleRecord,
    pub kind: AlertRuleKind,
    pub target: Target,
    pub active: bool,
    pub payload: serde_json::Value,
}

pub(crate) fn apply_signal(
    conn: &mut PgConnection,
    pending: PendingSignal,
    now: DateTime<Utc>,
    summary: &mut EvaluationSummary,
) -> Result<(), GoalsError> {
    let PendingSignal {
        rule,
        kind,
        target,
        active,
        payload,
    } = pending;
    let existing = load_live_states(conn, &rule, kind, target)?;
    match decide(&existing, active) {
        AlertAction::Insert => {
            let record = AlertRecord {
                id: Uuid::new_v4(),
                org_id: rule.org_id,
                bot_id: rule.bot_id,
                branch_id: rule.branch_id,
                rule_id: Some(rule.id),
                rule_kind: kind.as_str().to_string(),
                scope: target.scope.as_str().to_string(),
                objective_id: target.objective_id,
                key_result_id: target.key_result_id,
                owner_id: target.owner_id,
                severity: kind.severity().to_string(),
                code: kind.code().to_string(),
                state: AlertState::Open.as_str().to_string(),
                payload,
                created_at: now,
                updated_at: now,
                acked_at: None,
                acked_by: None,
                resolved_at: None,
            };
            let inserted = diesel::insert_into(okr_alerts::table)
                .values(&record)
                .on_conflict_do_nothing()
                .execute(conn)
                .map_err(|error| GoalsError::Database(error.to_string()))?;
            summary.inserted += inserted;
        }
        AlertAction::Resolve => {
            let resolved = diesel::update(
                okr_alerts::table
                    .filter(okr_alerts::org_id.eq(rule.org_id))
                    .filter(okr_alerts::branch_id.eq(rule.branch_id))
                    .filter(okr_alerts::rule_kind.eq(kind.as_str()))
                    .filter(okr_alerts::scope.eq(target.scope.as_str()))
                    .filter(okr_alerts::objective_id.eq(target.objective_id))
                    .filter(okr_alerts::key_result_id.eq(target.key_result_id))
                    .filter(okr_alerts::state.ne(AlertState::Resolved.as_str())),
            )
            .set((
                okr_alerts::state.eq(AlertState::Resolved.as_str()),
                okr_alerts::resolved_at.eq(Some(now)),
                okr_alerts::updated_at.eq(now),
            ))
            .execute(conn)
            .map_err(|error| GoalsError::Database(error.to_string()))?;
            summary.resolved += resolved;
        }
        AlertAction::Keep => {}
    }
    Ok(())
}

fn load_live_states(
    conn: &mut PgConnection,
    rule: &AlertRuleRecord,
    kind: AlertRuleKind,
    target: Target,
) -> Result<Vec<AlertState>, GoalsError> {
    let rows = okr_alerts::table
        .filter(okr_alerts::org_id.eq(rule.org_id))
        .filter(okr_alerts::branch_id.eq(rule.branch_id))
        .filter(okr_alerts::rule_kind.eq(kind.as_str()))
        .filter(okr_alerts::scope.eq(target.scope.as_str()))
        .filter(okr_alerts::objective_id.eq(target.objective_id))
        .filter(okr_alerts::key_result_id.eq(target.key_result_id))
        .filter(okr_alerts::state.ne(AlertState::Resolved.as_str()))
        .select(okr_alerts::state)
        .load::<String>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    Ok(rows
        .into_iter()
        .map(|state| AlertState::parse(&state).unwrap_or(AlertState::Open))
        .collect())
}
