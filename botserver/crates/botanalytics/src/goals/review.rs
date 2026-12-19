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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ReviewPage {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) next_cursor: Option<i64>,
    pub(crate) has_more: bool,
}

/// Bounded page of the ranked actionable snapshot. Arithmetic is saturating so
/// a forged cursor near `i64::MAX` can never panic or wrap.
pub(crate) fn page_bounds(total: usize, offset: i64, limit: i64) -> ReviewPage {
    let limit = limit.clamp(1, MAX_PAGE_SIZE);
    let offset = offset.max(0);
    let total_i64 = total as i64;
    let start = offset.min(total_i64) as usize;
    let end = offset.saturating_add(limit).min(total_i64) as usize;
    let has_more = end < total;
    ReviewPage {
        start,
        end,
        next_cursor: if has_more { Some(end as i64) } else { None },
        has_more,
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
        let milestone_gates = super::milestone_review::load_milestone_gates_for_review(
            &mut conn,
            org_id,
            branch_id,
            &actor,
            &viewer_ids,
            &filters,
            now,
        )?;
        let mut briefing = briefing_for_snapshot(
            &mut conn,
            org_id,
            branch_id,
            &actor,
            &viewer_ids,
            &filters,
            &snapshot,
            now,
        )?;
        if let Some(object) = briefing.as_object_mut() {
            object.insert(
                "milestone_gates".to_string(),
                serde_json::to_value(&milestone_gates)
                    .unwrap_or(serde_json::Value::Null),
            );
        }
        // #4280 — target/acceptance revisions are separate events in the
        // Weekly Review, never folded into a check-in or silent score change.
        let target_change_events = super::commitment::load_target_change_events(
            &mut conn,
            org_id,
            branch_id,
            &actor,
            &viewer_ids,
            &filters,
        )?;
        let total = snapshot.items.len() as i64;
        let page = page_bounds(snapshot.items.len(), offset, limit);
        let items: Vec<ReviewItem> = snapshot.items[page.start..page.end].to_vec();
        let next_cursor = page
            .next_cursor
            .map(|end| format!("c{}", end));
        let has_more = page.has_more;
        let partial = has_more || snapshot.truncated;
        let complete = !partial;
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
            "milestone_gates": milestone_gates,
            "briefing": briefing,
            "target_change_events": target_change_events,
        }))
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    Ok(Json(payload))
}
