//! Goals dashboard aggregate (#2075), split out of `update_key_result.rs` when
//! the audit trail (#3221) pushed that file toward the 450-line limit.
//!
//! #3249 — every aggregate here reads the **live** set only: an archived
//! objective contributes nothing to the totals, the badge counts, the average
//! progress/score or the upcoming check-ins. Its key results are excluded too,
//! because they are aggregated through the objective that owns them.
//!
//! #3251 — the aggregate is read through the same unit-aware visibility rule as
//! the list and the export: a private objective of a colleague and a team
//! objective outside the caller's unit subtree are absent from every number,
//! never counted and then hidden.

use super::period_resolve::PeriodResolver;
use super::*;

pub async fn get_dashboard(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Query(query): Query<DashboardQuery>,
) -> Result<Json<GoalsDashboard>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let viewer_ids = viewer_ids(&pool, &user);
    let viewer_id = user.user_id;
    let is_admin = user.is_admin();

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| GoalsError::Database(e.to_string()))?;

        // One clock date for the period resolver and every effective grade, so
        // the list, the badges, the cards and the tiles cannot disagree at
        // midnight or after a filter change.
        let now = Utc::now();
        let today = now.date_naive();
        // #3250 — the dashboard reads through the same period resolver as the
        // list and the export: `?period=current` means the same window here.
        let period_key = match query
            .period
            .as_deref()
            .map(str::trim)
            .filter(|period| !period.is_empty() && !period.eq_ignore_ascii_case("all"))
        {
            Some(period) => {
                let resolver = PeriodResolver::load(&mut conn, org_id, branch_id, now)?;
                Some(
                    resolver
                        .resolve_key(period)
                        .unwrap_or_else(|| period.to_string()),
                )
            }
            None => None,
        };
        // #3251/#4219 — the level filter is parsed strictly, exactly like the
        // objectives list, so an invalid level is a typed 422 on both surfaces.
        let level = match query.level.as_deref().map(str::trim).filter(|value| {
            !value.is_empty() && !value.eq_ignore_ascii_case("all")
        }) {
            Some(value) => Some(HierarchyLevel::parse(value)?),
            None => None,
        };
        let actor = super::org_unit_store::load_scope(
            &mut conn,
            org_id,
            branch_id,
            viewer_id,
            &viewer_ids,
            is_admin,
        )?;
        let live: Vec<ObjectiveRecord> = live_objectives(org_id, branch_id, period_key.as_deref())
            .load::<ObjectiveRecord>(&mut conn)
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let visible: Vec<ObjectiveRecord> = live
            .into_iter()
            .filter(|record| {
                super::objective_visible_in_scope(
                    &actor,
                    &record.visibility,
                    record.owner_id,
                    record.department_id,
                    record.team_id,
                    &viewer_ids,
                )
            })
            .filter(|record| level.map(|level| record.level == level.as_str()).unwrap_or(true))
            .filter(|record| query.owner_id.map(|owner| record.owner_id == owner).unwrap_or(true))
            .collect();

        // Derive the effective grade for the entire matching set with one
        // as-of date and the same viewer scope as the list. Counts and the
        // average use this projection, never the possibly-stale stored columns.
        let views = grade_views_for(&mut conn, org_id, branch_id, &visible, today)?;
        let grade_views: Vec<ObjectiveGradeView> = visible
            .iter()
            .filter_map(|record| views.get(&record.id).copied())
            .collect();
        let (total, completed, at_risk, average_score) = summarize_views(&grade_views);
        let avg_progress = average_score * 100.0;

        // The key-result aggregates belong to the visible live objectives only.
        let mut live_objective_ids: Vec<Uuid> = visible.iter().map(|record| record.id).collect();
        live_objective_ids.sort_unstable();
        live_objective_ids.dedup();

        let total_key_results: i64 = okr_key_results::table
            .filter(okr_key_results::org_id.eq(org_id))
            .filter(okr_key_results::branch_id.eq(branch_id))
            .filter(okr_key_results::objective_id.eq_any(&live_objective_ids))
            .count()
            .get_result(&mut conn)
            .unwrap_or(0);

        let at_risk_key_results: i64 = okr_key_results::table
            .filter(okr_key_results::org_id.eq(org_id))
            .filter(okr_key_results::branch_id.eq(branch_id))
            .filter(okr_key_results::objective_id.eq_any(&live_objective_ids))
            .filter(okr_key_results::status.eq("at_risk"))
            .count()
            .get_result(&mut conn)
            .unwrap_or(0);

        let upcoming_krs = match okr_key_results::table
            .filter(okr_key_results::org_id.eq(org_id))
            .filter(okr_key_results::branch_id.eq(branch_id))
            .filter(okr_key_results::objective_id.eq_any(&live_objective_ids))
            .filter(okr_key_results::due_date.is_not_null())
            .order(okr_key_results::due_date.asc())
            .limit(5)
            .load::<KeyResultRecord>(&mut conn)
        {
            Ok(krs) => krs,
            Err(error) => {
                log::warn!("upcoming key results query failed: {error}");
                Vec::new()
            }
        };

        let upcoming_check_ins: Vec<UpcomingCheckIn> = upcoming_krs
            .into_iter()
            .map(|kr| UpcomingCheckIn {
                key_result_id: kr.id,
                key_result_title: kr.title,
                objective_title: String::new(),
                due_date: kr.due_date,
            })
            .collect();

        let (stale_key_results, missed_deadline_key_results) = if live_objective_ids.is_empty() {
            (0, 0)
        } else {
            let key_results: Vec<KeyResultRecord> = okr_key_results::table
                .filter(okr_key_results::org_id.eq(org_id))
                .filter(okr_key_results::branch_id.eq(branch_id))
                .filter(okr_key_results::objective_id.eq_any(&live_objective_ids))
                .load::<KeyResultRecord>(&mut conn)
                .unwrap_or_default();
            let last_check_ins = super::alerts_eval::load_last_check_ins(&mut conn, org_id, branch_id)
                .unwrap_or_default();
            let threshold = super::alerts_store::load_enabled_rules(&mut conn, org_id, branch_id)
                .map(|rules| super::review_query::cadence_threshold(&rules))
                .unwrap_or(super::cadence::DEFAULT_CADENCE_DAYS);
            let today = Utc::now().date_naive();
            let objectives_by_id: std::collections::HashMap<Uuid, &ObjectiveRecord> =
                visible.iter().map(|record| (record.id, record)).collect();
            let mut stale = 0_i64;
            let mut missed = 0_i64;
            for key_result in &key_results {
                let objective = objectives_by_id.get(&key_result.objective_id).copied();
                let evaluation = super::cadence::evaluate_cadence(&super::cadence::CadenceInput {
                    today,
                    status: &key_result.status,
                    objective_status: objective.map(|record| record.status.as_str()),
                    start_value: key_result.start_value.to_f64().unwrap_or(0.0),
                    target_value: key_result.target_value.to_f64().unwrap_or(0.0),
                    current_value: key_result.current_value.to_f64().unwrap_or(0.0),
                    due_date: key_result.due_date,
                    period_start: objective.and_then(|record| record.period_start),
                    period_end: objective.and_then(|record| record.period_end),
                    last_evidence_on: last_check_ins.get(&key_result.id).copied(),
                    last_evidence_at: None,
                    created_on: key_result.created_at.date_naive(),
                    threshold_days: threshold,
                    run_status: None,
                    run_reason: None,
                    last_run_at: None,
                    auto_check_in: None,
                    has_open_task: false,
                });
                if evaluation.evidence_stale {
                    stale += 1;
                }
                if evaluation.missed_deadline {
                    missed += 1;
                }
            }
            (stale, missed)
        };

        Ok::<_, GoalsError>(GoalsDashboard {
            total_objectives: total,
            completed_objectives: completed,
            at_risk_objectives: at_risk,
            total_key_results,
            at_risk_key_results,
            average_score,
            average_progress: avg_progress,
            upcoming_check_ins,
            recent_activity: vec![],
            stale_key_results,
            missed_deadline_key_results,
        })
    })
    .await
    .map_err(|e| GoalsError::Database(e.to_string()))??;

    Ok(Json(result))
}

/// Counts and mean score of a set of effective objective views. Shared by the
/// dashboard tiles and the unit tests so the aggregate cannot drift from the
/// card projection.
pub(crate) fn summarize_views(views: &[ObjectiveGradeView]) -> (i64, i64, i64, f32) {
    let total = views.len() as i64;
    let completed = views
        .iter()
        .filter(|view| view.status == ObjectiveStatus::Completed)
        .count() as i64;
    let at_risk = views
        .iter()
        .filter(|view| view.status == ObjectiveStatus::AtRisk)
        .count() as i64;
    let average_score = if views.is_empty() {
        0.0
    } else {
        let sum: f64 = views.iter().map(|view| f64::from(view.score)).sum();
        round_score(sum / views.len() as f64)
    };
    (total, completed, at_risk, average_score)
}

/// The live objectives of one workspace, optionally narrowed to one period.
/// Archived rows never contribute to an aggregate (#3249). The optional period
/// filter resolves to its canonical key before it gets here (#3250).
fn live_objectives(
    org_id: Uuid,
    branch_id: Uuid,
    period: Option<&str>,
) -> okr_objectives::BoxedQuery<'static, diesel::pg::Pg> {
    let mut query = okr_objectives::table
        .filter(okr_objectives::org_id.eq(org_id))
        .filter(okr_objectives::branch_id.eq(branch_id))
        .filter(okr_objectives::archived_at.is_null())
        .into_boxed();
    if let Some(period) = period {
        query = match legacy_period_alias(period) {
            Some(legacy) => query.filter(
                okr_objectives::period
                    .eq(period.to_string())
                    .or(okr_objectives::period.eq(legacy)),
            ),
            None => query.filter(okr_objectives::period.eq(period.to_string())),
        };
    }
    query
}


#[cfg(test)]
#[path = "dashboard_tests.rs"]
mod dashboard_tests;
