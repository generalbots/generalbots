//! #3374/#4220/#4221 — the weekly review of the workspace.
//!
//! Scope and filters are applied before the bounded scan, categories come from
//! the shared cadence evaluator, and the response separates the loaded page
//! from the full authorized counts, filter options, cursor and briefing. The
//! client may only announce an all-clear after a successful complete query
//! with zero matches.

use super::briefing::briefing_for_snapshot;
use super::review_query::{load_review_snapshot, DEFAULT_PAGE_SIZE, MAX_PAGE_SIZE};
use super::review_types::*;
use super::*;

fn parse_cursor(raw: Option<&str>) -> i64 {
    raw.map(str::trim)
        .map(|value| value.strip_prefix('c').unwrap_or(value))
        .and_then(|value| value.parse::<i64>().ok())
        .unwrap_or(0)
        .max(0)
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
    let filters = ReviewFilters::from_query(&query);
    let offset = parse_cursor(query.cursor.as_deref());
    let limit = query
        .limit
        .unwrap_or(DEFAULT_PAGE_SIZE)
        .clamp(1, MAX_PAGE_SIZE);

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
        let briefing = briefing_for_snapshot(
            &mut conn,
            org_id,
            branch_id,
            &actor,
            &viewer_ids,
            &filters,
            &snapshot,
            now,
        )?;
        let total = snapshot.items.len() as i64;
        let start = offset.min(total) as usize;
        let end = (offset + limit).min(total) as usize;
        let items: Vec<ReviewItem> = snapshot.items[start..end].to_vec();
        let next_cursor = if (end as i64) < total {
            Some(format!("c{}", end))
        } else {
            None
        };
        let has_more = next_cursor.is_some();
        let partial = has_more || snapshot.truncated;
        let complete = !snapshot.truncated;
        Ok::<_, GoalsError>(serde_json::json!({
            "generated_at": snapshot.generated_at,
            "total": total,
            "authorized_total": snapshot.authorized_total,
            "page_count": items.len(),
            "counts": snapshot.counts,
            "items": items,
            "cursor": next_cursor,
            "next_cursor": next_cursor,
            "has_more": has_more,
            "truncated": snapshot.truncated,
            "partial": partial,
            "complete": complete,
            "page_size": limit,
            "threshold_days": snapshot.threshold_days,
            "filter_options": snapshot.filter_options,
            "filters": {
                "period": filters.period,
                "owner": filters.owner,
                "team": filters.team,
            },
            "briefing": briefing,
        }))
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    Ok(Json(payload))
}
