//! Goals dashboard aggregate (#2075), split out of `update_key_result.rs` when
//! the audit trail (#3221) pushed that file toward the 450-line limit.

use super::*;

pub async fn get_dashboard(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
) -> Result<Json<GoalsDashboard>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| GoalsError::Database(e.to_string()))?;

        let total: i64 = okr_objectives::table
            .filter(okr_objectives::org_id.eq(org_id))
            .filter(okr_objectives::branch_id.eq(branch_id))
            .count()
            .get_result(&mut conn)
            .unwrap_or(0);

        let completed: i64 = okr_objectives::table
            .filter(okr_objectives::org_id.eq(org_id))
            .filter(okr_objectives::branch_id.eq(branch_id))
            .filter(okr_objectives::status.eq("completed"))
            .count()
            .get_result(&mut conn)
            .unwrap_or(0);

        let at_risk: i64 = okr_objectives::table
            .filter(okr_objectives::org_id.eq(org_id))
            .filter(okr_objectives::branch_id.eq(branch_id))
            .filter(okr_objectives::status.eq("at_risk"))
            .count()
            .get_result(&mut conn)
            .unwrap_or(0);

        let total_key_results: i64 = okr_key_results::table
            .filter(okr_key_results::org_id.eq(org_id))
            .filter(okr_key_results::branch_id.eq(branch_id))
            .count()
            .get_result(&mut conn)
            .unwrap_or(0);

        let at_risk_key_results: i64 = okr_key_results::table
            .filter(okr_key_results::org_id.eq(org_id))
            .filter(okr_key_results::branch_id.eq(branch_id))
            .filter(okr_key_results::status.eq("at_risk"))
            .count()
            .get_result(&mut conn)
            .unwrap_or(0);

        let objectives = match okr_objectives::table
            .filter(okr_objectives::org_id.eq(org_id))
            .filter(okr_objectives::branch_id.eq(branch_id))
            .select(okr_objectives::progress)
            .load::<BigDecimal>(&mut conn)
        {
            Ok(objectives) => objectives,
            Err(error) => {
                log::warn!("goals dashboard progress query failed: {error}");
                Vec::new()
            }
        };

        let avg_progress = if objectives.is_empty() {
            0.0
        } else {
            let sum: f32 = objectives.iter().map(|p| p.to_f32().unwrap_or(0.0)).sum();
            sum / objectives.len() as f32
        };

        let upcoming_krs = match okr_key_results::table
            .filter(okr_key_results::org_id.eq(org_id))
            .filter(okr_key_results::branch_id.eq(branch_id))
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

        Ok::<_, GoalsError>(GoalsDashboard {
            total_objectives: total,
            completed_objectives: completed,
            at_risk_objectives: at_risk,
            total_key_results,
            at_risk_key_results,
            average_score: round_score(f64::from(avg_progress) / 100.0),
            average_progress: avg_progress,
            upcoming_check_ins,
            recent_activity: vec![],
        })
    })
    .await
    .map_err(|e| GoalsError::Database(e.to_string()))??;

    Ok(Json(result))
}
