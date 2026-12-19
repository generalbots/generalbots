//! Weekly goals digest (#3217) — one JSON summary, no send side effect.

use std::collections::BTreeMap;

use super::alerts::{scope_ok, within_window, AlertRuleKind};
use super::alerts_eval::{load_key_results, load_last_check_ins, load_objectives};
use super::alerts_store::load_enabled_rules;
use super::alerts_types::*;
use super::cadence::{evaluate_cadence, is_closed_status, CadenceInput, DEFAULT_CADENCE_DAYS};
use super::*;

#[derive(Debug, diesel::QueryableByName)]
struct SeverityCountRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    severity: String,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    count: i64,
}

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
            rule.rule_kind == AlertRuleKind::CheckInOverdue.as_str()
                && rule.key_result_id.is_none()
                && rule.objective_id.is_none()
        })
        .and_then(|rule| rule.threshold_days)
        .unwrap_or(DEFAULT_CADENCE_DAYS as i32)
        .max(1);
    let objectives_by_id: std::collections::HashMap<Uuid, &ObjectiveScope> =
        objectives.iter().map(|objective| (objective.id, objective)).collect();
    // Archived objectives and their key results leave every aggregate (#3249).
    let key_results: Vec<KeyResultScope> = key_results
        .into_iter()
        .filter(|key_result| objectives_by_id.contains_key(&key_result.objective_id))
        .collect();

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
        .filter(|key_result| !is_closed_status(&key_result.status))
        .filter_map(|key_result| {
            let objective = objectives_by_id.get(&key_result.objective_id).copied();
            let last_check_in = last_check_ins.get(&key_result.id).copied();
            let evaluation = evaluate_cadence(&CadenceInput {
                today: now.date_naive(),
                status: &key_result.status,
                objective_status: objective.map(|objective| objective.status.as_str()),
                start_value: key_result.start_value.to_f64().unwrap_or(0.0),
                target_value: key_result.target_value.to_f64().unwrap_or(0.0),
                current_value: key_result.current_value.to_f64().unwrap_or(0.0),
                due_date: key_result.due_date,
                period_start: objective.and_then(|objective| objective.period_start),
                period_end: objective.and_then(|objective| objective.period_end),
                last_evidence_on: last_check_in,
                last_evidence_at: None,
                created_on: key_result.created_at.date_naive(),
                threshold_days: i64::from(threshold),
                run_status: None,
                run_reason: None,
                last_run_at: None,
                auto_check_in: None,
                has_open_task: false,
            });
            evaluation.evidence_stale.then(|| DigestCheckIn {
                key_result_id: key_result.id,
                key_result_title: key_result.title.clone(),
                objective_id: key_result.objective_id,
                owner_id: key_result.owner_id,
                days_since_check_in: evaluation.evidence_age_days,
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
        .filter(okr_alerts::created_at.le(now))
        .order(okr_alerts::created_at.desc())
        .limit(500)
        .load::<AlertRecord>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    let total_new_alerts = okr_alerts::table
        .filter(okr_alerts::org_id.eq(org_id))
        .filter(okr_alerts::branch_id.eq(branch_id))
        .filter(okr_alerts::created_at.ge(since))
        .filter(okr_alerts::created_at.le(now))
        .count()
        .get_result::<i64>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    let mut new_alerts: Vec<GoalAlert> = alert_rows
        .into_iter()
        .filter(|row| {
            scope_ok(row.org_id, row.branch_id, org_id, branch_id)
                && within_window(row.created_at, now, window_days)
        })
        .map(GoalAlert::from)
        .collect();
    new_alerts.truncate(500);
    // Severity totals cover the whole window, not just the 500 sampled rows,
    // so a large alert burst does not under-report critical/warning counts.
    let severity_rows = diesel::sql_query(
        "SELECT severity, COUNT(*) AS count FROM okr_alerts \
          WHERE org_id = $1 AND branch_id = $2 \
            AND created_at >= $3 AND created_at <= $4 \
          GROUP BY severity",
    )
    .bind::<diesel::sql_types::Uuid, _>(org_id)
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Timestamptz, _>(since)
    .bind::<diesel::sql_types::Timestamptz, _>(now)
    .load::<SeverityCountRow>(conn)
    .map_err(|error| GoalsError::Database(error.to_string()))?;
    let alerts_by_severity: BTreeMap<String, i64> = severity_rows
        .into_iter()
        .map(|row| (row.severity, row.count))
        .collect();

    Ok(GoalsDigest {
        generated_at: now,
        window_days,
        objectives_total: objectives.len() as i64,
        objectives_at_risk,
        overdue_check_ins,
        new_alert_count: total_new_alerts,
        new_alerts,
        alerts_by_severity,
    })
}
