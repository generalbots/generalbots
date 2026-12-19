//! #4221 — HTTP handlers of the weekly briefing.

use super::activity::ActivityContext;
use super::briefing::{record_briefing_once, week_key};
use super::review_query::load_review_snapshot;
use super::review_types::*;
use super::*;
use serde_json::{json, Value};
/// `GET /api/goals/briefing` — the factual weekly briefing payload.
pub async fn get_weekly_briefing(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Query(query): Query<ReviewQuery>,
) -> Result<Json<Value>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let viewer_ids = viewer_ids(&pool, &user);
    let viewer_id = user.user_id;
    let is_admin = user.is_admin();
    let filters = ReviewFilters::from_query(&query);
    let payload = tokio::task::spawn_blocking(move || {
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
        let now = Utc::now();
        let snapshot = load_review_snapshot(
            &mut conn,
            org_id,
            branch_id,
            &actor,
            &viewer_ids,
            &filters,
            now,
        )?;
        super::briefing::briefing_for_snapshot(
            &mut conn,
            org_id,
            branch_id,
            &actor,
            &viewer_ids,
            &filters,
            &snapshot,
            now,
        )
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    Ok(Json(payload))
}

/// `POST /api/goals/briefing/record` — idempotent delivery marker for the
/// weekly job. Admin-only; retrying the same week returns `delivered: false`.
pub async fn record_weekly_briefing(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Query(query): Query<ReviewQuery>,
) -> Result<Json<Value>, GoalsError> {
    if !user.is_admin() {
        return Err(GoalsError::Forbidden("briefing_record_requires_admin".to_string()));
    }
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let viewer_ids = viewer_ids(&pool, &user);
    let viewer_id = user.user_id;
    let is_admin = user.is_admin();
    let filters = ReviewFilters::from_query(&query);
    let payload = tokio::task::spawn_blocking(move || {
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
        let now = Utc::now();
        let snapshot = load_review_snapshot(
            &mut conn,
            org_id,
            branch_id,
            &actor,
            &viewer_ids,
            &filters,
            now,
        )?;
        let briefing = super::briefing::briefing_for_snapshot(
            &mut conn,
            org_id,
            branch_id,
            &actor,
            &viewer_ids,
            &filters,
            &snapshot,
            now,
        )?;
        let key = week_key(org_id, branch_id, filters.period.as_deref(), now);
        let bot_id = super::alerts_store::bot_for_branch_ids(&mut conn, branch_id);
        let delivered = record_briefing_once(
            &mut conn,
            ActivityContext::new(org_id, bot_id, branch_id, viewer_id),
            &key,
            json!({
                "counts": briefing["counts"],
                "total_actionable": briefing["total_actionable"],
                "total_authorized": briefing["total_authorized"],
                "complete": briefing["complete"],
            }),
            now,
        )?;
        Ok::<_, GoalsError>(json!({
            "delivered": delivered,
            "duplicate": !delivered,
            "week_key": key,
            "briefing": briefing,
        }))
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    Ok(Json(payload))
}
