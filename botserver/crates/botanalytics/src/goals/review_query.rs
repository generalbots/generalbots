//! Bounded, scope-first review query (#4220) shared by the weekly review and
//! the executive briefing (#4221).

use super::cadence::{evaluate_cadence, next_action, severity, CadenceInput, DEFAULT_CADENCE_DAYS};
use super::review_types::*;
use super::*;
use diesel::sql_types::{Array, BigInt, Bool, Nullable, Text, Uuid as SqlUuid};
use chrono::DateTime;
use std::collections::BTreeMap;

/// Maximum rows inspected in one request. The scan happens AFTER viewer scope
/// and every filter, so 500 healthy alphabetically-early results cannot hide a
/// later failure; if the workspace exceeds this cap the response is explicitly
/// marked truncated and never all-clear.
pub(crate) const REVIEW_SCAN_LIMIT: i64 = 5_000;
/// Default and hard cap of a returned page (the query itself stays bounded too).
pub(crate) const DEFAULT_PAGE_SIZE: i64 = 100;
pub(crate) const MAX_PAGE_SIZE: i64 = 500;

const VISIBILITY_PREDICATE: &str = " \
    ($3::boolean OR o.owner_id = ANY($4::uuid[]) OR lower(o.visibility) = 'organization' \
     OR (lower(o.visibility) <> 'private' AND ( \
         (o.team_id IS NULL AND (o.department_id IS NULL OR o.department_id = ANY($5::uuid[]))) \
         OR o.team_id = ANY($5::uuid[]) \
     )))";

const REVIEW_ROWS_SQL: &str = "SELECT o.id AS objective_id, o.title AS objective_title, o.period, o.level, \
        o.visibility, o.owner_id AS objective_owner, o.department_id, o.team_id, \
        tu.name AS team_name, du.name AS department_name, o.status AS objective_status, \
        k.id AS key_result_id, k.title AS key_result_title, k.owner_id AS key_result_owner, \
        COALESCE(NULLIF(u.username, ''), u.email) AS owner_name, k.unit, \
        k.start_value::double precision AS baseline, \
        k.current_value::double precision AS current, \
        k.target_value::double precision AS target, \
        k.status AS kr_status, k.due_date, o.period_start, o.period_end, \
        k.created_at AS kr_created_at, \
        last.created_at AS last_evidence_at, last.source AS last_evidence_source, \
        last.new_value::double precision AS last_value, \
        prev.new_value::double precision AS previous_value, \
        prev.created_at AS previous_evidence_at, \
        r.id::text AS run_id, r.status AS run_status, r.reason AS run_reason, \
        r.auto_check_in, r.last_run_at, r.next_checkpoint_at, \
        t.id AS task_id, t.title AS task_title \
    FROM okr_key_results k \
    JOIN okr_objectives o ON o.id = k.objective_id \
    LEFT JOIN okr_org_units tu ON tu.id = o.team_id \
    LEFT JOIN okr_org_units du ON du.id = o.department_id \
    LEFT JOIN users u ON u.id = k.owner_id \
    LEFT JOIN LATERAL ( \
        SELECT c.created_at, c.source, c.new_value \
          FROM okr_checkins c \
         WHERE c.key_result_id = k.id \
         ORDER BY c.created_at DESC LIMIT 1 \
    ) last ON TRUE \
    LEFT JOIN LATERAL ( \
        SELECT p.new_value, p.created_at \
          FROM okr_checkins p \
         WHERE p.key_result_id = k.id \
         ORDER BY p.created_at DESC OFFSET 1 LIMIT 1 \
    ) prev ON TRUE \
    LEFT JOIN LATERAL ( \
        SELECT r.id, r.status, r.reason, r.auto_check_in, r.last_run_at, \
               r.next_checkpoint_at \
          FROM goal_runs r \
         WHERE r.key_result_id = k.id \
         ORDER BY r.created_at DESC LIMIT 1 \
    ) r ON TRUE \
    LEFT JOIN LATERAL ( \
        SELECT t.id, t.title \
          FROM tasks t \
         WHERE t.status NOT IN ('done', 'completed', 'cancelled') \
           AND t.branch_id = k.branch_id \
           AND t.tags @> ARRAY['key-result:' || k.id::text] \
         ORDER BY t.created_at DESC LIMIT 1 \
    ) t ON TRUE \
    WHERE k.org_id = $1 AND k.branch_id = $2 AND o.archived_at IS NULL \
      AND {VISIBILITY_PREDICATE} \
      AND ($6::text IS NULL OR o.period = $6) \
      AND ($7::uuid IS NULL OR k.owner_id = $7 OR o.owner_id = $7) \
      AND ($8::uuid IS NULL OR o.department_id = $8 OR o.team_id = $8) \
    ORDER BY o.title, k.title, k.id, o.id \
    LIMIT $9";

const AUTHORIZED_COUNT_SQL: &str = "SELECT COUNT(*) AS count \
    FROM okr_key_results k JOIN okr_objectives o ON o.id = k.objective_id \
    WHERE k.org_id = $1 AND k.branch_id = $2 AND o.archived_at IS NULL \
      AND {VISIBILITY_PREDICATE} \
      AND ($6::text IS NULL OR o.period = $6) \
      AND ($7::uuid IS NULL OR k.owner_id = $7 OR o.owner_id = $7) \
      AND ($8::uuid IS NULL OR o.department_id = $8 OR o.team_id = $8)";

const PERIOD_OPTIONS_SQL: &str = "SELECT DISTINCT o.period AS value \
    FROM okr_key_results k JOIN okr_objectives o ON o.id = k.objective_id \
    WHERE k.org_id = $1 AND k.branch_id = $2 AND o.archived_at IS NULL \
      AND {VISIBILITY_PREDICATE} \
    ORDER BY value LIMIT 200";

const OWNER_OPTIONS_SQL: &str = "SELECT DISTINCT k.owner_id AS id, \
        COALESCE(NULLIF(u.username, ''), u.email, '') AS name \
    FROM okr_key_results k JOIN okr_objectives o ON o.id = k.objective_id \
    LEFT JOIN users u ON u.id = k.owner_id \
    WHERE k.org_id = $1 AND k.branch_id = $2 AND o.archived_at IS NULL \
      AND {VISIBILITY_PREDICATE} \
    ORDER BY name, id LIMIT 500";

const TEAM_OPTIONS_SQL: &str = "SELECT id, COALESCE(name, '') AS name FROM ( \
        SELECT o.team_id AS id, tu.name AS name \
          FROM okr_key_results k JOIN okr_objectives o ON o.id = k.objective_id \
          LEFT JOIN okr_org_units tu ON tu.id = o.team_id \
         WHERE k.org_id = $1 AND k.branch_id = $2 AND o.archived_at IS NULL \
           AND o.team_id IS NOT NULL AND {VISIBILITY_PREDICATE} \
        UNION \
        SELECT o.department_id AS id, du.name AS name \
          FROM okr_key_results k JOIN okr_objectives o ON o.id = k.objective_id \
          LEFT JOIN okr_org_units du ON du.id = o.department_id \
         WHERE k.org_id = $1 AND k.branch_id = $2 AND o.archived_at IS NULL \
           AND o.department_id IS NOT NULL AND {VISIBILITY_PREDICATE} \
    ) units WHERE id IS NOT NULL ORDER BY name, id LIMIT 500";

#[derive(Debug, diesel::QueryableByName)]
struct CountRow {
    #[diesel(sql_type = BigInt)]
    count: i64,
}

#[derive(Debug, diesel::QueryableByName)]
struct ValueRow {
    #[diesel(sql_type = Text)]
    value: String,
}

#[derive(Debug, diesel::QueryableByName)]
struct OptionRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    name: String,
}

fn render_sql(template: &str) -> String {
    template.replace("{VISIBILITY_PREDICATE}", VISIBILITY_PREDICATE)
}

pub(crate) fn cadence_threshold(
    rules: &[super::alerts_types::AlertRuleRecord],
) -> i64 {
    rules
        .iter()
        .find(|rule| {
            rule.rule_kind == super::alerts::AlertRuleKind::CheckInOverdue.as_str()
                && rule.key_result_id.is_none()
                && rule.objective_id.is_none()
        })
        .and_then(|rule| rule.threshold_days)
        .map(i64::from)
        .unwrap_or(DEFAULT_CADENCE_DAYS)
        .max(1)
}

pub(crate) fn build_item(
    row: &ReviewRow,
    today: chrono::NaiveDate,
    threshold_days: i64,
) -> Option<ReviewItem> {
    let evaluation = evaluate_cadence(&CadenceInput {
        today,
        status: &row.kr_status,
        objective_status: Some(&row.objective_status),
        start_value: row.baseline,
        target_value: row.target,
        current_value: row.current,
        due_date: row.due_date,
        period_start: row.period_start,
        period_end: row.period_end,
        last_evidence_on: row.last_evidence_at.map(|at| at.date_naive()),
        last_evidence_at: row.last_evidence_at,
        created_on: row.kr_created_at.date_naive(),
        threshold_days,
        run_status: row.run_status.as_deref(),
        run_reason: row.run_reason.as_deref(),
        last_run_at: row.last_run_at,
        auto_check_in: row.auto_check_in,
        has_open_task: row.task_id.is_some(),
    });
    if !evaluation.is_actionable() {
        return None;
    }
    let trend = match (row.last_value, row.previous_value) {
        (Some(last), Some(previous)) => Some(last - previous),
        _ => None,
    };
    let days_overdue = row
        .due_date
        .filter(|due| *due < today)
        .map(|due| (today - due).num_days());
    Some(ReviewItem {
        objective_id: row.objective_id,
        objective_title: row.objective_title.clone(),
        key_result_id: row.key_result_id,
        key_result_title: row.key_result_title.clone(),
        period: row.period.clone(),
        level: row.level.clone(),
        owner_id: row.key_result_owner,
        owner_name: row.owner_name.clone(),
        unit: row.unit.clone(),
        department_id: row.department_id,
        team_id: row.team_id,
        team_name: row.team_name.clone(),
        department_name: row.department_name.clone(),
        baseline: row.baseline,
        current: row.current,
        target: row.target,
        trend,
        key_result_created_at: row.kr_created_at,
        last_evidence_at: row.last_evidence_at,
        last_evidence_source: row.last_evidence_source.clone(),
        previous_evidence_at: row.previous_evidence_at,
        due_date: row.due_date,
        days_overdue,
        evidence_age_days: evaluation.evidence_age_days,
        has_data: row.last_evidence_at.is_some(),
        next_action: next_action(&evaluation.categories),
        reasons: evaluation.categories.clone(),
        categories: evaluation.categories,
        next_run_at: row.next_checkpoint_at,
        run_id: row.run_id.clone(),
        run_status: row.run_status.clone(),
        run_reason: row.run_reason.clone(),
        task_id: row.task_id,
        task_title: row.task_title.clone(),
    })
}

pub(crate) fn load_review_snapshot(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    actor: &super::org_unit_rules::ActorScope,
    viewer_ids: &[Uuid],
    filters: &ReviewFilters,
    now: DateTime<Utc>,
) -> Result<ReviewSnapshot, GoalsError> {
    let readable_units = actor.readable_units();
    let is_admin = actor.is_admin;
    let rules = super::alerts_store::load_enabled_rules(conn, org_id, branch_id)?;
    let threshold_days = cadence_threshold(&rules);

    let rows = diesel::sql_query(render_sql(REVIEW_ROWS_SQL))
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<Bool, _>(is_admin)
    .bind::<Array<SqlUuid>, _>(viewer_ids.to_vec())
    .bind::<Array<SqlUuid>, _>(readable_units.clone())
    .bind::<Nullable<Text>, _>(filters.period.clone())
    .bind::<Nullable<SqlUuid>, _>(filters.owner)
    .bind::<Nullable<SqlUuid>, _>(filters.team)
    .bind::<BigInt, _>(REVIEW_SCAN_LIMIT + 1)
    .load::<ReviewRow>(conn)
    .map_err(|error| GoalsError::Database(error.to_string()))?;

    let truncated = rows.len() as i64 > REVIEW_SCAN_LIMIT;
    let today = now.date_naive();
    let mut items: Vec<ReviewItem> = rows
        .iter()
        .take(REVIEW_SCAN_LIMIT as usize)
        .filter(|row| {
            super::objective_visible_in_scope(
                actor,
                &row.visibility,
                row.objective_owner,
                row.department_id,
                row.team_id,
                viewer_ids,
            )
        })
        .filter_map(|row| build_item(row, today, threshold_days))
        .collect();
    items.sort_by(|left, right| {
        severity(&left.categories)
            .cmp(&severity(&right.categories))
            .then_with(|| left.objective_title.cmp(&right.objective_title))
            .then_with(|| left.key_result_title.cmp(&right.key_result_title))
            .then_with(|| left.key_result_id.cmp(&right.key_result_id))
            .then_with(|| left.objective_id.cmp(&right.objective_id))
    });
    let mut counts: BTreeMap<String, i64> = BTreeMap::new();
    for item in &items {
        for category in &item.categories {
            *counts.entry((*category).to_string()).or_insert(0) += 1;
        }
    }
    let filter_options = load_filter_options(
        conn,
        org_id,
        branch_id,
        is_admin,
        viewer_ids,
        &readable_units,
    )?;
    let authorized_total = load_authorized_count(
        conn,
        org_id,
        branch_id,
        is_admin,
        viewer_ids,
        &readable_units,
        filters,
    )?;
    Ok(ReviewSnapshot {
        items,
        counts,
        filter_options,
        authorized_total,
        truncated,
        threshold_days,
        generated_at: now,
    })
}

fn load_authorized_count(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    is_admin: bool,
    viewer_ids: &[Uuid],
    readable_units: &[Uuid],
    filters: &ReviewFilters,
) -> Result<i64, GoalsError> {
    diesel::sql_query(render_sql(AUTHORIZED_COUNT_SQL))
        .bind::<SqlUuid, _>(org_id)
        .bind::<SqlUuid, _>(branch_id)
        .bind::<Bool, _>(is_admin)
        .bind::<Array<SqlUuid>, _>(viewer_ids.to_vec())
        .bind::<Array<SqlUuid>, _>(readable_units.to_vec())
        .bind::<Nullable<Text>, _>(filters.period.clone())
        .bind::<Nullable<SqlUuid>, _>(filters.owner)
        .bind::<Nullable<SqlUuid>, _>(filters.team)
        .get_result::<CountRow>(conn)
        .map(|row| row.count)
        .map_err(|error| GoalsError::Database(error.to_string()))
}

fn load_filter_options(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    is_admin: bool,
    viewer_ids: &[Uuid],
    readable_units: &[Uuid],
) -> Result<ReviewFilterOptions, GoalsError> {
    let periods = diesel::sql_query(render_sql(PERIOD_OPTIONS_SQL))
        .bind::<SqlUuid, _>(org_id)
        .bind::<SqlUuid, _>(branch_id)
        .bind::<Bool, _>(is_admin)
        .bind::<Array<SqlUuid>, _>(viewer_ids.to_vec())
        .bind::<Array<SqlUuid>, _>(readable_units.to_vec())
        .load::<ValueRow>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?
        .into_iter()
        .map(|row| row.value)
        .collect();
    let owners = diesel::sql_query(render_sql(OWNER_OPTIONS_SQL))
        .bind::<SqlUuid, _>(org_id)
        .bind::<SqlUuid, _>(branch_id)
        .bind::<Bool, _>(is_admin)
        .bind::<Array<SqlUuid>, _>(viewer_ids.to_vec())
        .bind::<Array<SqlUuid>, _>(readable_units.to_vec())
        .load::<OptionRow>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?
        .into_iter()
        .map(|row| FilterOption {
            id: row.id.to_string(),
            name: row.name,
        })
        .collect();
    let teams = diesel::sql_query(render_sql(TEAM_OPTIONS_SQL))
        .bind::<SqlUuid, _>(org_id)
        .bind::<SqlUuid, _>(branch_id)
        .bind::<Bool, _>(is_admin)
        .bind::<Array<SqlUuid>, _>(viewer_ids.to_vec())
        .bind::<Array<SqlUuid>, _>(readable_units.to_vec())
        .load::<OptionRow>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?
        .into_iter()
        .map(|row| FilterOption {
            id: row.id.to_string(),
            name: row.name,
        })
        .collect();
    Ok(ReviewFilterOptions {
        periods,
        owners,
        teams,
    })
}
