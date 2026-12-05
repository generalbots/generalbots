//! `POST /api/goals/periods/:key/roll` handler (#3250).
//!
//! Split from `period_roll.rs` when the transactional executor reached the
//! 450-line limit: the executor owns the plan and the writes, this file owns
//! the HTTP request, the preview flag and the report assembly.

use chrono::Utc;

use super::period_resolve::PeriodResolver;
use super::period_roll::{commit_plan, load_sources, resolve_target, TargetResolution};
use super::period_roll_plan::plan_roll;
use super::period_store;
use super::*;

/// `POST /api/goals/periods/:key/roll`.
pub async fn roll_period(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(key): Path<String>,
    Json(req): Json<RollPeriodRequest>,
) -> Result<Json<RollOutcome>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let actor = user.user_id;
    let outcome = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let now = Utc::now();
        let resolver = PeriodResolver::load(&mut conn, org_id, branch_id, now)?;
        let source = resolver
            .resolve(&key)
            .ok_or_else(|| GoalsError::PeriodNotFound { key: key.clone() })?;
        if source.source == PeriodSource::Rolling {
            return Err(GoalsError::RollRefused {
                code: "source_is_rolling",
            });
        }
        let target = resolve_target(&mut conn, &resolver, org_id, branch_id, &source, &req)?;
        let target_window = target.window().clone();
        let dry_run = req.dry_run.unwrap_or(false);
        let sources = load_sources(&mut conn, org_id, branch_id, &source.key)?;
        let objective_ids: Vec<Uuid> = sources.iter().map(|row| row.objective.id).collect();
        let carry = period_store::carry_flags(&mut conn, org_id, branch_id, &objective_ids)?;
        let existing = period_store::existing_roll_links(
            &mut conn,
            org_id,
            branch_id,
            &target_window.key,
        )?;
        let plan = plan_roll(
            &sources,
            &carry,
            req.objective_ids.as_deref(),
            &existing,
            &target_window.key,
            target_window.start_date,
            target_window.end_date,
            now,
        );
        let mut items = if dry_run {
            plan.items.clone()
        } else {
            conn.transaction::<Vec<RollItem>, GoalsError, _>(|conn| {
                if let TargetResolution::Pending { row, .. } = &target {
                    period_store::insert_period(conn, org_id, branch_id, row, Some(actor))?;
                }
                commit_plan(
                    conn,
                    org_id,
                    branch_id,
                    actor,
                    &source.key,
                    &target_window.key,
                    plan.clone(),
                )
            })?
        };
        append_unknown_selections(&mut items, req.objective_ids.as_deref(), &objective_ids);
        items.sort_by(|left, right| {
            source_position(left.objective_id, &objective_ids)
                .cmp(&source_position(right.objective_id, &objective_ids))
                .then_with(|| left.objective_id.cmp(&right.objective_id))
        });
        Ok::<_, GoalsError>((source, target, target_window, dry_run, items))
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;

    let (source, target, target_window, dry_run, items) = outcome;
    let count = |status: RollItemStatus| {
        items
            .iter()
            .filter(|item| item.status == status)
            .count()
    };
    let carried = count(RollItemStatus::Carried);
    let already_carried = count(RollItemStatus::AlreadyCarried);
    let skipped_not_opted_in = count(RollItemStatus::SkippedNotOptedIn);
    let skipped_archived = count(RollItemStatus::SkippedArchived);
    let created_period = !dry_run && matches!(target, TargetResolution::Pending { .. });
    Ok(Json(RollOutcome {
        from_period: source.key,
        to_period: target_window.key.clone(),
        target: target_window,
        dry_run,
        created_period,
        carried,
        already_carried,
        skipped_not_opted_in,
        skipped_archived,
        items,
    }))
}

fn source_position(objective_id: Uuid, order: &[Uuid]) -> usize {
    order
        .iter()
        .position(|candidate| *candidate == objective_id)
        .unwrap_or(usize::MAX)
}

/// An id the caller explicitly selected but that is not part of the source
/// period still gets a typed line instead of silently disappearing.
fn append_unknown_selections(items: &mut Vec<RollItem>, explicit: Option<&[Uuid]>, known: &[Uuid]) {
    let Some(explicit) = explicit else {
        return;
    };
    for objective_id in explicit {
        if known.contains(objective_id) {
            continue;
        }
        items.push(RollItem {
            objective_id: *objective_id,
            title: String::new(),
            status: RollItemStatus::SkippedNotInPeriod,
            new_objective_id: None,
            key_results: 0,
        });
    }
}
