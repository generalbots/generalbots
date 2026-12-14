//! #3374 — the weekly review of the workspace.
//!
//! One read for the owner-focused workflow the Goals dashboard recovery work
//! (#3362) points at: overdue check-ins, off-track results, failed automations
//! and outcomes waiting for review. The query is one statement over
//! `okr_key_results` + `okr_objectives` with lateral reads for the last two
//! check-ins and the newest run, so a page of items never becomes N+1.
//!
//! Every number is read, never inferred: a key result with no evidence is
//! flagged `has_data = false` instead of being rendered as zero progress. The
//! caller's unit/visibility scope is applied here, so the review can never
//! expose another team's private objective.

use super::*;
use chrono::{DateTime, Duration, NaiveDate};
use diesel::sql_types::{Bool, Date, Double, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct ReviewQuery {
    period: Option<String>,
    owner: Option<Uuid>,
    team: Option<Uuid>,
}

#[derive(Debug, diesel::QueryableByName)]
struct ReviewRow {
    #[diesel(sql_type = SqlUuid)]
    objective_id: Uuid,
    #[diesel(sql_type = Text)]
    objective_title: String,
    #[diesel(sql_type = Text)]
    period: String,
    #[diesel(sql_type = Text)]
    level: String,
    #[diesel(sql_type = Text)]
    visibility: String,
    #[diesel(sql_type = SqlUuid)]
    objective_owner: Uuid,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    department_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    team_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<Text>)]
    team_name: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    department_name: Option<String>,
    #[diesel(sql_type = Text)]
    objective_status: String,
    #[diesel(sql_type = SqlUuid)]
    key_result_id: Uuid,
    #[diesel(sql_type = Text)]
    key_result_title: String,
    #[diesel(sql_type = SqlUuid)]
    key_result_owner: Uuid,
    #[diesel(sql_type = Nullable<Text>)]
    owner_name: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    unit: Option<String>,
    #[diesel(sql_type = Double)]
    baseline: f64,
    #[diesel(sql_type = Double)]
    current: f64,
    #[diesel(sql_type = Double)]
    target: f64,
    #[diesel(sql_type = Text)]
    kr_status: String,
    #[diesel(sql_type = Nullable<Date>)]
    due_date: Option<NaiveDate>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    last_evidence_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Text>)]
    last_evidence_source: Option<String>,
    #[diesel(sql_type = Nullable<Double>)]
    last_value: Option<f64>,
    #[diesel(sql_type = Nullable<Double>)]
    previous_value: Option<f64>,
    #[diesel(sql_type = Nullable<Text>)]
    run_id: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    run_status: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    run_reason: Option<String>,
    #[diesel(sql_type = Nullable<Bool>)]
    auto_check_in: Option<bool>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    last_run_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    next_checkpoint_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    task_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<Text>)]
    task_title: Option<String>,
}

/// One review line. `categories` is a machine list (`failed_automation`,
/// `pending_approval`, `overdue_check_in`, `off_track`, `missing_data`) so the
/// client localizes the labels; the numbers travel raw.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ReviewItem {
    objective_id: Uuid,
    objective_title: String,
    key_result_id: Uuid,
    key_result_title: String,
    period: String,
    level: String,
    owner_id: Uuid,
    owner_name: Option<String>,
    unit: Option<String>,
    department_id: Option<Uuid>,
    team_id: Option<Uuid>,
    team_name: Option<String>,
    department_name: Option<String>,
    baseline: f64,
    current: f64,
    target: f64,
    trend: Option<f64>,
    last_evidence_at: Option<DateTime<Utc>>,
    last_evidence_source: Option<String>,
    due_date: Option<NaiveDate>,
    days_overdue: Option<i64>,
    has_data: bool,
    categories: Vec<&'static str>,
    next_action: &'static str,
    next_run_at: Option<DateTime<Utc>>,
    run_id: Option<String>,
    run_status: Option<String>,
    run_reason: Option<String>,
    task_id: Option<Uuid>,
    task_title: Option<String>,
}

const WEEKLY_WINDOW_DAYS: i64 = 7;

fn row_categories(row: &ReviewRow, today: NaiveDate) -> Vec<&'static str> {
    let mut categories = Vec::new();
    let failure = row.run_status.as_deref() == Some("failed");
    let failure_pause = row.run_status.as_deref() == Some("paused")
        && row.run_reason.as_deref() == Some("failure_limit");
    if failure || failure_pause {
        categories.push("failed_automation");
    }
    if row.task_id.is_some() {
        categories.push("pending_task");
    }
    let auto = row.auto_check_in == Some(true);
    let run_ran = row.last_run_at.is_some();
    let reviewed_after_run = match (row.last_evidence_at, row.last_run_at) {
        (Some(evidence), Some(run)) => evidence >= run,
        _ => false,
    };
    if !auto
        && run_ran
        && !failure
        && !failure_pause
        && !reviewed_after_run
        && row.run_status.as_deref() != Some("stopped")
    {
        categories.push("pending_approval");
    }
    let overdue = row.due_date.is_some_and(|due| due < today);
    let stale = row.last_evidence_at.map_or(true, |at| {
        at < Utc::now() - Duration::days(WEEKLY_WINDOW_DAYS)
    });
    if overdue && stale {
        categories.push("overdue_check_in");
    }
    if row.kr_status == "at_risk" || row.objective_status == "at_risk" {
        categories.push("off_track");
    }
    if overdue && row.last_evidence_at.is_none() {
        categories.push("missing_data");
    }
    categories
}

fn next_action(categories: &[&'static str]) -> &'static str {
    if categories.contains(&"pending_approval") {
        "review_outcome"
    } else if categories.contains(&"failed_automation") {
        "fix_run"
    } else if categories.contains(&"pending_task") {
        "open_task"
    } else if categories.contains(&"overdue_check_in") || categories.contains(&"missing_data") {
        "check_in"
    } else {
        "review"
    }
}

fn severity(categories: &[&'static str]) -> u8 {
    if categories.contains(&"failed_automation") {
        0
    } else if categories.contains(&"pending_approval") {
        1
    } else if categories.contains(&"pending_task") {
        2
    } else if categories.contains(&"overdue_check_in") {
        3
    } else if categories.contains(&"off_track") {
        4
    } else {
        5
    }
}

/// `GET /api/goals/review` — the weekly review, branch- and unit-scoped.
pub async fn get_weekly_review(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Query(query): Query<ReviewQuery>,
) -> Result<Json<serde_json::Value>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let viewer_ids = viewer_ids(&pool, &user);
    let viewer_id = user.user_id;
    let is_admin = user.is_admin();
    let period = query
        .period
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string);
    let owner = query.owner;
    let team = query.team;

    let items = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let actor = super::org_unit_store::load_scope(
            &mut conn,
            org_id,
            branch_id,
            viewer_id,
            &viewer_ids,
            is_admin,
        )?;
        let rows = diesel::sql_query(
            "SELECT o.id AS objective_id, o.title AS objective_title, o.period, o.level, \
                    o.visibility, o.owner_id AS objective_owner, o.department_id, o.team_id, \
                    tu.name AS team_name, du.name AS department_name, \
                    o.status AS objective_status, \
                    k.id AS key_result_id, k.title AS key_result_title, \
                    k.owner_id AS key_result_owner, \
                    COALESCE(NULLIF(u.username, ''), u.email) AS owner_name, k.unit, \
                    k.start_value::double precision AS baseline, \
                    k.current_value::double precision AS current, \
                    k.target_value::double precision AS target, \
                    k.status AS kr_status, k.due_date, \
                    last.created_at AS last_evidence_at, last.source AS last_evidence_source, \
                    last.new_value::double precision AS last_value, \
                    prev.new_value::double precision AS previous_value, \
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
                    SELECT p.new_value \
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
                     WHERE t.status NOT IN ('done', 'cancelled') \
                       AND t.tags @> ARRAY['key-result:' || k.id::text] \
                     ORDER BY t.created_at DESC LIMIT 1 \
               ) t ON TRUE \
              WHERE k.org_id = $1 AND k.branch_id = $2 AND o.archived_at IS NULL \
              ORDER BY o.title, k.title \
              LIMIT 500",
        )
        .bind::<SqlUuid, _>(org_id)
        .bind::<SqlUuid, _>(branch_id)
        .load::<ReviewRow>(&mut conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;

        let today = Utc::now().date_naive();
        let mut items: Vec<ReviewItem> = rows
            .into_iter()
            .filter(|row| {
                super::objective_visible_in_scope(
                    &actor,
                    &row.visibility,
                    row.objective_owner,
                    row.department_id,
                    row.team_id,
                    &viewer_ids,
                )
            })
            .filter(|row| period.as_ref().map_or(true, |period| &row.period == period))
            .filter(|row| {
                owner.map_or(true, |owner| {
                    row.key_result_owner == owner || row.objective_owner == owner
                })
            })
            .filter(|row| {
                team.map_or(true, |team| {
                    row.department_id == Some(team) || row.team_id == Some(team)
                })
            })
            .filter_map(|row| {
                let categories = row_categories(&row, today);
                if categories.is_empty() {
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
                    objective_title: row.objective_title,
                    key_result_id: row.key_result_id,
                    key_result_title: row.key_result_title,
                    period: row.period,
                    level: row.level,
                    owner_id: row.key_result_owner,
                    owner_name: row.owner_name,
                    unit: row.unit,
                    department_id: row.department_id,
                    team_id: row.team_id,
                    team_name: row.team_name,
                    department_name: row.department_name,
                    baseline: row.baseline,
                    current: row.current,
                    target: row.target,
                    trend,
                    last_evidence_at: row.last_evidence_at,
                    last_evidence_source: row.last_evidence_source,
                    due_date: row.due_date,
                    days_overdue,
                    has_data: row.last_evidence_at.is_some(),
                    next_action: next_action(&categories),
                    categories,
                    next_run_at: row.next_checkpoint_at,
                    run_id: row.run_id,
                    run_status: row.run_status,
                    run_reason: row.run_reason,
                    task_id: row.task_id,
                    task_title: row.task_title,
                })
            })
            .collect();
        items.sort_by(|a, b| {
            severity(&a.categories)
                .cmp(&severity(&b.categories))
                .then_with(|| a.objective_title.cmp(&b.objective_title))
                .then_with(|| a.key_result_title.cmp(&b.key_result_title))
        });
        Ok::<_, GoalsError>(items)
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;

    let mut counts = serde_json::Map::new();
    for item in &items {
        for category in &item.categories {
            let current = counts.get(*category).and_then(|v| v.as_i64()).unwrap_or(0);
            counts.insert((*category).to_string(), serde_json::json!(current + 1));
        }
    }
    Ok(Json(serde_json::json!({
        "generated_at": Utc::now(),
        "total": items.len(),
        "counts": counts,
        "items": items,
    })))
}
