//! #4221 — the executive weekly briefing.
//!
//! Built on the same bounded, scope-first snapshot as the weekly review. It
//! compares the current reasons against the previous weekly window, keeps the
//! factual briefing usable without AI, and attaches a deterministic recovery
//! proposal with supporting evidence and expected impact. Any outreach or task
//! execution still requires preview and explicit confirmation (#4222).

use super::activity::{insert_activity, ActivityContext, ActivityDraft, OkrActivityType};
use super::review_types::*;
use super::*;
use chrono::{DateTime, Datelike};
use diesel::sql_types::{Bool, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use serde_json::{json, Value};

/// Window used to compare "since the previous review" when no explicit date is
/// provided.
pub(crate) const BRIEFING_WINDOW_DAYS: i64 = 7;

#[derive(Debug, Clone, serde::Serialize)]
pub struct RecoveredRisk {
    pub key_result_id: Uuid,
    pub key_result_title: String,
    pub objective_id: Uuid,
    pub objective_title: String,
    pub owner_id: Uuid,
    pub owner_name: Option<String>,
    pub resolved_at: Option<DateTime<Utc>>,
}

#[derive(Debug, diesel::QueryableByName)]
struct RecoveredRow {
    #[diesel(sql_type = Nullable<SqlUuid>)]
    key_result_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<Text>)]
    key_result_title: Option<String>,
    #[diesel(sql_type = SqlUuid)]
    objective_id: Uuid,
    #[diesel(sql_type = Text)]
    objective_title: String,
    #[diesel(sql_type = Text)]
    visibility: String,
    #[diesel(sql_type = SqlUuid)]
    objective_owner: Uuid,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    department_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    team_id: Option<Uuid>,
    #[diesel(sql_type = SqlUuid)]
    key_result_owner: Uuid,
    #[diesel(sql_type = Nullable<Text>)]
    owner_name: Option<String>,
    #[diesel(sql_type = Text)]
    period: String,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    resolved_at: Option<DateTime<Utc>>,
}

#[derive(Debug, diesel::QueryableByName)]
struct BoolRow {
    #[diesel(sql_type = Bool)]
    value: bool,
}

/// Whether this is the workspace's first review (no earlier audit or alert).
fn first_review(conn: &mut PgConnection, org_id: Uuid, branch_id: Uuid, since: DateTime<Utc>) -> Result<bool, GoalsError> {
    diesel::sql_query(
        "SELECT NOT ( \
            EXISTS (SELECT 1 FROM okr_activity_log \
                     WHERE org_id = $1 AND branch_id = $2 AND created_at < $3) \
            OR EXISTS (SELECT 1 FROM okr_alerts \
                     WHERE org_id = $1 AND branch_id = $2 AND created_at < $3) \
         ) AS value",
    )
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<Timestamptz, _>(since)
    .get_result::<BoolRow>(conn)
    .map(|row| row.value)
    .map_err(|error| GoalsError::Database(error.to_string()))
}

fn load_recovered(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    actor: &super::org_unit_rules::ActorScope,
    viewer_ids: &[Uuid],
    filters: &ReviewFilters,
    since: DateTime<Utc>,
    current: &[Uuid],
) -> Result<Vec<RecoveredRisk>, GoalsError> {
    let mut rows = diesel::sql_query(
        "SELECT a.key_result_id, k.title AS key_result_title, o.id AS objective_id, \
                o.title AS objective_title, o.visibility, o.owner_id AS objective_owner, \
                o.department_id, o.team_id, k.owner_id AS key_result_owner, \
                COALESCE(NULLIF(u.username, ''), u.email) AS owner_name, o.period, \
                a.resolved_at \
           FROM okr_alerts a \
           JOIN okr_objectives o ON o.id = a.objective_id \
           LEFT JOIN okr_key_results k ON k.id = a.key_result_id \
           LEFT JOIN users u ON u.id = k.owner_id \
          WHERE a.org_id = $1 AND a.branch_id = $2 \
            AND a.state = 'resolved' AND a.resolved_at >= $3 \
            AND o.archived_at IS NULL AND k.id IS NOT NULL \
          ORDER BY a.resolved_at DESC LIMIT 500",
    )
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<Timestamptz, _>(since)
    .load::<RecoveredRow>(conn)
    .map_err(|error| GoalsError::Database(error.to_string()))?;
    // A stale result that later received a fresh reading is recovered even
    // when it never had an alert row: the previous reading is older than the
    // cadence window and the latest one is inside this review window.
    let recovered_by_reading = diesel::sql_query(
        "SELECT k.id AS key_result_id, k.title AS key_result_title, o.id AS objective_id, \
                o.title AS objective_title, o.visibility, o.owner_id AS objective_owner, \
                o.department_id, o.team_id, k.owner_id AS key_result_owner, \
                COALESCE(NULLIF(u.username, ''), u.email) AS owner_name, o.period, \
                latest.created_at AS resolved_at \
           FROM okr_key_results k JOIN okr_objectives o ON o.id = k.objective_id \
           LEFT JOIN users u ON u.id = k.owner_id \
           JOIN LATERAL (SELECT c.created_at FROM okr_checkins c \
                WHERE c.key_result_id = k.id ORDER BY c.created_at DESC LIMIT 1) latest ON TRUE \
          WHERE k.org_id = $1 AND k.branch_id = $2 AND o.archived_at IS NULL \
            AND latest.created_at >= $3 \
            AND EXISTS (SELECT 1 FROM okr_checkins old \
                         WHERE old.key_result_id = k.id \
                           AND old.created_at < $3 - interval '7 days') \
          ORDER BY latest.created_at DESC LIMIT 500",
    )
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<Timestamptz, _>(since)
    .load::<RecoveredRow>(conn)
    .map_err(|error| GoalsError::Database(error.to_string()))?;
    rows.extend(recovered_by_reading);
    let mut seen = std::collections::HashSet::new();
    let mut recovered = Vec::new();
    for row in rows {
        let Some(key_result_id) = row.key_result_id else {
            continue;
        };
        if current.contains(&key_result_id) || !seen.insert(key_result_id) {
            continue;
        }
        if !super::objective_visible_in_scope(
            actor,
            &row.visibility,
            row.objective_owner,
            row.department_id,
            row.team_id,
            viewer_ids,
        ) {
            continue;
        }
        if let Some(period) = filters.period.as_ref() {
            if &row.period != period {
                continue;
            }
        }
        if let Some(owner) = filters.owner {
            if row.key_result_owner != owner && row.objective_owner != owner {
                continue;
            }
        }
        if let Some(team) = filters.team {
            if row.department_id != Some(team) && row.team_id != Some(team) {
                continue;
            }
        }
        recovered.push(RecoveredRisk {
            key_result_id,
            key_result_title: row.key_result_title.unwrap_or_default(),
            objective_id: row.objective_id,
            objective_title: row.objective_title,
            owner_id: row.key_result_owner,
            owner_name: row.owner_name,
            resolved_at: row.resolved_at,
        });
    }
    Ok(recovered)
}

fn moves_away(item: &ReviewItem) -> bool {
    let Some(trend) = item.trend else {
        return false;
    };
    if trend.abs() < f64::EPSILON {
        return false;
    }
    let higher_is_better = item.target >= item.baseline;
    if higher_is_better {
        trend < 0.0
    } else {
        trend > 0.0
    }
}

/// Deterministic factual classification of one actionable result against the
/// previous review cutoff. Pure, so before/at/after and recovered cases can be
/// asserted without a database.
pub(crate) fn classify_change(item: &ReviewItem, since: DateTime<Utc>) -> &'static str {
    let created_recent = item.key_result_created_at >= since;
    let evidence_recent = item
        .last_evidence_at
        .is_some_and(|at| at >= since);
    let first_reading = evidence_recent && item.previous_evidence_at.is_none();
    if created_recent || first_reading {
        "new"
    } else if evidence_recent && moves_away(item) {
        "worsened"
    } else {
        "unresolved"
    }
}

/// Factual recovery proposal: supporting evidence plus the measurable target.
/// It is never executed automatically; the client must preview and confirm.
pub(crate) fn recovery_proposal(item: &ReviewItem) -> Value {
    let target_gap = item.target - item.current;
    json!({
        "kind": "recover",
        "expected_value": item.target,
        "expected_delta": target_gap,
        "direction": if item.target >= item.baseline { "increase" } else { "decrease" },
        "unit": item.unit,
        "requires_preview": true,
        "requires_approval": true,
        "supporting_evidence": {
            "baseline": item.baseline,
            "current": item.current,
            "target": item.target,
            "trend": item.trend,
            "last_evidence_at": item.last_evidence_at,
            "last_evidence_source": item.last_evidence_source,
            "evidence_age_days": item.evidence_age_days,
            "reasons": item.reasons,
        }
    })
}

/// Build the briefing JSON returned both on its own endpoint and as the
/// `briefing` section of `GET /api/goals/review`.
pub(crate) fn build_briefing(
    snapshot: &ReviewSnapshot,
    recovered: Vec<RecoveredRisk>,
    first: bool,
    since: DateTime<Utc>,
    filters: &ReviewFilters,
) -> Value {
    let mut counts = serde_json::Map::new();
    counts.insert("new".to_string(), json!(0));
    counts.insert("worsened".to_string(), json!(0));
    counts.insert("unresolved".to_string(), json!(0));
    counts.insert("recovered".to_string(), json!(recovered.len()));
    let mut items = Vec::with_capacity(snapshot.items.len());
    let mut stale_evidence = Vec::new();
    let mut decisions = Vec::new();
    for item in &snapshot.items {
        let change = classify_change(item, since);
        let count = counts.get(change).and_then(Value::as_i64).unwrap_or(0);
        counts.insert(change.to_string(), json!(count + 1));
        let proposal = recovery_proposal(item);
        items.push(json!({
            "change": change,
            "decision_due": true,
            "carried": change == "unresolved",
            "recovery_proposal": proposal,
            "item": item,
        }));
        stale_evidence.push(json!({
            "key_result_id": item.key_result_id,
            "key_result_title": item.key_result_title,
            "objective_id": item.objective_id,
            "owner_name": item.owner_name,
            "last_evidence_at": item.last_evidence_at,
            "last_evidence_source": item.last_evidence_source,
            "evidence_age_days": item.evidence_age_days,
            "next_action": item.next_action,
            "reasons": item.reasons,
            "run_id": item.run_id,
            "has_data": item.has_data,
        }));
        decisions.push(json!({
            "key_result_id": item.key_result_id,
            "key_result_title": item.key_result_title,
            "objective_title": item.objective_title,
            "owner_name": item.owner_name,
            "unit": item.unit,
            "next_action": item.next_action,
            "categories": item.categories,
            "due_date": item.due_date,
            "last_evidence_at": item.last_evidence_at,
            "last_evidence_source": item.last_evidence_source,
            "run_id": item.run_id,
            "task_id": item.task_id,
            "carried": change == "unresolved",
            "change": change,
            "recovery_proposal": recovery_proposal(item),
        }));
    }
    let complete = !snapshot.truncated;
    json!({
        "generated_at": snapshot.generated_at,
        "since": since,
        "window_days": BRIEFING_WINDOW_DAYS,
        "first_review": first,
        "complete": complete,
        "truncated": snapshot.truncated,
        "period": filters.period,
        "team": filters.team,
        "counts": counts,
        "category_counts": snapshot.counts,
        "total_actionable": snapshot.items.len(),
        "total_authorized": snapshot.authorized_total,
        "items": items,
        "changes": items,
        "recovered": recovered,
        "stale_evidence": stale_evidence,
        "decisions": decisions,
    })
}

fn since_from(now: DateTime<Utc>) -> DateTime<Utc> {
    now - chrono::Duration::days(BRIEFING_WINDOW_DAYS)
}

/// Loads the previous-window comparison and builds the briefing for a snapshot
/// already loaded by the review endpoint.
pub(crate) fn briefing_for_snapshot(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    actor: &super::org_unit_rules::ActorScope,
    viewer_ids: &[Uuid],
    filters: &ReviewFilters,
    snapshot: &ReviewSnapshot,
    now: DateTime<Utc>,
) -> Result<Value, GoalsError> {
    let since = since_from(now);
    let current: Vec<Uuid> = snapshot.items.iter().map(|item| item.key_result_id).collect();
    let recovered = load_recovered(
        conn,
        org_id,
        branch_id,
        actor,
        viewer_ids,
        filters,
        since,
        &current,
    )?;
    let first = first_review(conn, org_id, branch_id, since)?;
    Ok(build_briefing(snapshot, recovered, first, since, filters))
}

/// Stable idempotency key of one weekly briefing: Monday (UTC) of the week,
/// branch and selected period. Retrying the same weekly job reuses this key.
pub(crate) fn week_key(org_id: Uuid, branch_id: Uuid, period: Option<&str>, now: DateTime<Utc>) -> String {
    let today = now.date_naive();
    let weekday = today.weekday().num_days_from_monday() as i64;
    let monday = today - chrono::Duration::days(weekday);
    format!(
        "weekly-briefing:{org_id}:{branch_id}:{}:{monday}",
        period.unwrap_or("*")
    )
}

/// Records one briefing delivery exactly once. A retry returns `false` and
/// writes nothing; the advisory lock closes the concurrent retry window.
pub(crate) fn record_briefing_once(
    conn: &mut PgConnection,
    context: ActivityContext,
    key: &str,
    summary: Value,
    now: DateTime<Utc>,
) -> Result<bool, GoalsError> {
    conn.transaction::<bool, GoalsError, _>(|conn| {
        diesel::sql_query("SELECT pg_advisory_xact_lock(hashtext($1))")
            .bind::<Text, _>(key)
            .execute(conn)
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let exists = diesel::sql_query(
            "SELECT EXISTS ( \
                SELECT 1 FROM okr_activity_log \
                 WHERE org_id = $1 AND branch_id = $2 AND activity_type = $3 \
                   AND metadata->>'week_key' = $4 \
             ) AS value",
        )
        .bind::<SqlUuid, _>(context.org_id)
        .bind::<SqlUuid, _>(context.branch_id)
        .bind::<Text, _>(OkrActivityType::WeeklyBriefing.as_str())
        .bind::<Text, _>(key)
        .get_result::<BoolRow>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?
        .value;
        if exists {
            return Ok(false);
        }
        let draft = ActivityDraft::new(context, OkrActivityType::WeeklyBriefing).metadata(json!({
            "week_key": key,
            "recorded_at": now,
            "summary": summary,
        }));
        insert_activity(conn, draft)?;
        Ok(true)
    })
}


#[cfg(test)]
#[path = "briefing_tests.rs"]
mod briefing_tests;
