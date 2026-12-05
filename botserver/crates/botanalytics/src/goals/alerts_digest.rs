//! Weekly goals digest (#3217) — one JSON summary, no send side effect.

use std::collections::BTreeMap;

use super::alerts::{scope_ok, within_window, AlertRuleKind};
use super::alerts_eval::{load_key_results, load_last_check_ins, load_objectives};
use super::alerts_store::load_enabled_rules;
use super::alerts_types::*;
use super::*;

pub(crate) fn load_digest(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    window_days: i64,
    now: DateTime<Utc>,
) -> Result<GoalsDigest, GoalsError> {
    let objectives = load_objectives(conn, org_id, branch_id)?;
    let key_results = load_key_results(conn, org_id, branch_id)?;
    let last_check_ins = load_last_check_ins(conn, org_id, branch_id)?;
    let rules = load_enabled_rules(conn, org_id, branch_id)?;
    let threshold = rules
        .iter()
        .find(|rule| {
            rule.rule_kind == AlertRuleKind::CheckInOverdue.as_str() && rule.key_result_id.is_none()
        })
        .and_then(|rule| rule.threshold_days)
        .unwrap_or(14)
        .max(1);
    let today = now.date_naive();

    let objectives_at_risk = objectives
        .iter()
        .filter(|objective| {
            matches!(
                objective.status.to_ascii_lowercase().as_str(),
                "at_risk" | "off_track" | "behind"
            )
        })
        .map(|objective| DigestObjective {
            id: objective.id,
            title: objective.title.clone(),
            status: objective.status.clone(),
            progress_percent: (objective.progress.to_f32().unwrap_or(0.0) * 100.0)
                .clamp(0.0, 100.0),
            owner_id: objective.owner_id,
            period_end: objective.period_end,
            href: format!("app://goals?okr_id={}", objective.id),
        })
        .collect();

    let overdue_check_ins = key_results
        .iter()
        .filter(|key_result| key_result.status != "completed")
        .filter_map(|key_result| {
            let reference = last_check_ins
                .get(&key_result.id)
                .copied()
                .unwrap_or_else(|| key_result.created_at.date_naive());
            let days = today.signed_duration_since(reference).num_days();
            (days >= i64::from(threshold)).then(|| DigestCheckIn {
                key_result_id: key_result.id,
                key_result_title: key_result.title.clone(),
                objective_id: key_result.objective_id,
                owner_id: key_result.owner_id,
                days_since_check_in: days,
                href: format!(
                    "app://goals?okr_id={}&kr_id={}",
                    key_result.objective_id, key_result.id
                ),
            })
        })
        .collect();

    let since = now - chrono::Duration::days(window_days.clamp(1, 90));
    let alert_rows = okr_alerts::table
        .filter(okr_alerts::org_id.eq(org_id))
        .filter(okr_alerts::branch_id.eq(branch_id))
        .filter(okr_alerts::created_at.ge(since))
        .order(okr_alerts::created_at.desc())
        .limit(100)
        .load::<AlertRecord>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    let mut alerts_by_severity: BTreeMap<String, i64> = BTreeMap::new();
    let new_alerts: Vec<GoalAlert> = alert_rows
        .into_iter()
        .filter(|row| {
            scope_ok(row.org_id, row.branch_id, org_id, branch_id)
                && within_window(row.created_at, now, window_days)
        })
        .map(GoalAlert::from)
        .collect();
    alerts_by_severity.extend(super::alerts::count_by_severity(
        new_alerts.iter().map(|alert| alert.severity.as_str()),
    ));

    Ok(GoalsDigest {
        generated_at: now,
        window_days,
        objectives_total: objectives.len() as i64,
        objectives_at_risk,
        overdue_check_ins,
        new_alert_count: new_alerts.len() as i64,
        new_alerts,
        alerts_by_severity,
    })
}
