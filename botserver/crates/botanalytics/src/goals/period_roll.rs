//! Cycle rollover executor (#3250).
//!
//! `POST /api/goals/periods/:key/roll` creates (or reuses) the next period,
//! copies the objectives that opted in, and reports one typed line per
//! objective. The plan itself is pure (`period_roll_plan`); this module owns the
//! database work and the structural guarantees:
//!
//! * everything runs in one transaction, so a failed copy leaves no half cycle;
//! * the source objective, its key results and its check-ins are never touched;
//! * the rollover link is unique per (objective, target period), so rolling
//!   twice reports `already_carried` and writes nothing;
//! * a concurrent roll that loses the link insert removes the duplicate it just
//!   wrote instead of leaving two copies.

use chrono::Utc;
use std::collections::HashMap;

use super::activity::{
    insert_activity, objective_activity_value, ActivityContext, ActivityDraft, OkrActivityType,
};
use super::period_custom::{validate_key, validate_label};
use super::period_handlers::window_from_bounds;
use super::period_resolve::PeriodResolver;
use super::period_roll_plan::{plan_roll, RollPlan, RollSource};
use super::period_rule::{next_preset, PeriodRule};
use super::period_store::{self, NewPeriod};
use super::*;

/// The target of a rollover, before anything is written.
pub(crate) enum TargetResolution {
    /// An already-known window (`q3-2026` preset or a registered period).
    Existing(PeriodWindow),
    /// A new registered period the rollover is about to create.
    Pending {
        row: NewPeriod,
        window: PeriodWindow,
    },
}

impl TargetResolution {
    pub(crate) fn window(&self) -> &PeriodWindow {
        match self {
            Self::Existing(window) => window,
            Self::Pending { window, .. } => window,
        }
    }
}

/// The next window a source period implies. Pure: the rollover's "next cycle"
/// is derived from the source window and an optional calendar rule, never from
/// the wall clock, so a preview and a later confirm agree.
pub(crate) fn derive_next(
    source: &PeriodWindow,
    next_rule: Option<&str>,
    label: Option<&str>,
) -> Result<(String, String, NaiveDate, NaiveDate), GoalsError> {
    if source.source == PeriodSource::Preset {
        let (key, start, end) = next_preset(&source.key).ok_or(GoalsError::RollRefused {
            code: "no_successor",
        })?;
        let label = label.map(str::to_string).unwrap_or_else(|| key.clone());
        return Ok((key, label, start, end));
    }
    let key = validate_key(&format!("next-{}", source.key))?;
    let label = label.map(str::to_string).unwrap_or_else(|| key.clone());
    let (start, end) = derive_bounds(source, next_rule)?;
    Ok((key, label, start, end))
}

/// Bounds that follow `source`: one whole calendar unit for a rule, the same
/// span starting the day after the source ends otherwise.
fn derive_bounds(
    source: &PeriodWindow,
    next_rule: Option<&str>,
) -> Result<(NaiveDate, NaiveDate), GoalsError> {
    match next_rule.map(str::trim).filter(|rule| !rule.is_empty()) {
        Some(spec) => Ok(PeriodRule::parse(spec)?.successor_window(source.end_date)),
        None => Ok(super::period_rule::custom_following(
            source.start_date,
            source.end_date,
        )),
    }
}

pub(crate) fn resolve_target(
    conn: &mut PgConnection,
    resolver: &PeriodResolver,
    org_id: Uuid,
    branch_id: Uuid,
    source: &PeriodWindow,
    req: &RollPeriodRequest,
) -> Result<TargetResolution, GoalsError> {
    if let Some(requested) = req.to.as_deref().map(str::trim).filter(|to| !to.is_empty()) {
        if let Some(window) = resolver.resolve(requested) {
            if window.source == PeriodSource::Rolling {
                return Err(GoalsError::RollRefused {
                    code: "target_is_rolling",
                });
            }
            return Ok(TargetResolution::Existing(window));
        }
        // An explicit key the registry does not know: derive the dates and
        // register it with the rollover.
        let (start, end) = derive_bounds(source, req.next_rule.as_deref())?;
        let key = validate_key(requested)?;
        let label = validate_label(
            req.to_label
                .as_deref()
                .filter(|label| !label.trim().is_empty())
                .unwrap_or(&key),
        )?;
        let pending = pending_target(
            conn,
            org_id,
            branch_id,
            key,
            label,
            start,
            end,
            source,
        )?;
        return Ok(TargetResolution::Pending {
            row: pending.0,
            window: pending.1,
        });
    }
    if source.source == PeriodSource::Preset {
        let (key, preset_start, preset_end) =
            next_preset(&source.key).ok_or(GoalsError::RollRefused {
                code: "no_successor",
            })?;
        let following = next_preset(&key);
        let (next_start, next_end) = following
            .map(|(_, start, end)| (start, end))
            .unwrap_or((preset_end, preset_end));
        return Ok(TargetResolution::Existing(PeriodWindow {
            label: key.clone(),
            key,
            source: PeriodSource::Preset,
            rule: None,
            start_date: preset_start,
            end_date: preset_end,
            timezone: source.timezone.clone(),
            is_current: false,
            next_start_date: next_start,
            next_end_date: next_end,
        }));
    }
    let (key, label, start, end) =
        derive_next(source, req.next_rule.as_deref(), req.to_label.as_deref())?;
    if let Some(window) = resolver.resolve(&key) {
        if window.source == PeriodSource::Rolling {
            return Err(GoalsError::RollRefused {
                code: "target_is_rolling",
            });
        }
        return Ok(TargetResolution::Existing(window));
    }
    let (row, window) = pending_target(conn, org_id, branch_id, key, label, start, end, source)?;
    Ok(TargetResolution::Pending { row, window })
}

fn pending_target(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    key: String,
    label: String,
    start: NaiveDate,
    end: NaiveDate,
    source: &PeriodWindow,
) -> Result<(NewPeriod, PeriodWindow), GoalsError> {
    let key = validate_key(&key)?;
    let label = validate_label(&label)?;
    super::period_custom::validate_custom_range(start, end)?;
    let existing =
        period_store::overlapping_keys(conn, org_id, branch_id, start, end, None)?;
    if let Some(blocking) = super::period_custom::find_overlap(
        start,
        end,
        existing
            .iter()
            .map(|(key, start, end)| (key.as_str(), *start, *end)),
        None,
    ) {
        return Err(GoalsError::PeriodOverlap { key: blocking });
    }
    let timezone = source.timezone.clone();
    let window = window_from_bounds(&key, &label, start, end, &timezone);
    Ok((
        NewPeriod {
            key,
            label,
            source: PeriodSource::Custom.as_str().to_string(),
            rule: None,
            start_date: start,
            end_date: end,
            timezone,
        },
        window,
    ))
}

/// Load the live and archived objectives of the source period with their key
/// results. Ordered by creation so the report is stable.
pub(crate) fn load_sources(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    key: &str,
) -> Result<Vec<RollSource>, GoalsError> {
    let mut records = okr_objectives::table
        .filter(okr_objectives::org_id.eq(org_id))
        .filter(okr_objectives::branch_id.eq(branch_id))
        .filter(okr_objectives::period.eq(key))
        .load::<ObjectiveRecord>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    if let Some(alias) = legacy_period_alias(key) {
        let mut legacy = okr_objectives::table
            .filter(okr_objectives::org_id.eq(org_id))
            .filter(okr_objectives::branch_id.eq(branch_id))
            .filter(okr_objectives::period.eq(alias))
            .load::<ObjectiveRecord>(conn)
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        records.append(&mut legacy);
    }
    records.sort_by(|left, right| {
        left.created_at
            .cmp(&right.created_at)
            .then_with(|| left.id.cmp(&right.id))
    });
    records.dedup_by_key(|record| record.id);

    let ids: Vec<Uuid> = records.iter().map(|record| record.id).collect();
    let key_results = if ids.is_empty() {
        Vec::new()
    } else {
        okr_key_results::table
            .filter(okr_key_results::org_id.eq(org_id))
            .filter(okr_key_results::branch_id.eq(branch_id))
            .filter(okr_key_results::objective_id.eq_any(&ids))
            .order(okr_key_results::created_at.asc())
            .load::<KeyResultRecord>(conn)
            .map_err(|error| GoalsError::Database(error.to_string()))?
    };
    let mut by_objective: HashMap<Uuid, Vec<KeyResultRecord>> = HashMap::new();
    for key_result in key_results {
        by_objective
            .entry(key_result.objective_id)
            .or_default()
            .push(key_result);
    }
    Ok(records
        .into_iter()
        .map(|objective| {
            let key_results = by_objective.remove(&objective.id).unwrap_or_default();
            RollSource {
                objective,
                key_results,
            }
        })
        .collect())
}

/// Insert one planned objective with its parent cleared (the edge is written in
/// a second pass, once every copy exists).
fn insert_objective(conn: &mut PgConnection, objective: &ObjectiveRecord) -> Result<(), GoalsError> {
    let mut row = objective.clone();
    row.parent_id = None;
    diesel::insert_into(okr_objectives::table)
        .values(&row)
        .execute(conn)
        .map(|_| ())
        .map_err(|error| GoalsError::Database(error.to_string()))
}

fn insert_key_result(
    conn: &mut PgConnection,
    key_result: &KeyResultRecord,
) -> Result<(), GoalsError> {
    diesel::insert_into(okr_key_results::table)
        .values(key_result)
        .execute(conn)
        .map(|_| ())
        .map_err(|error| GoalsError::Database(error.to_string()))
}

/// Write the plan. Returns the items actually committed (a lost link race turns
/// a `carried` line into `already_carried` and deletes the duplicate).
pub(crate) fn commit_plan(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    actor: Uuid,
    source_key: &str,
    target_key: &str,
    plan: RollPlan,
) -> Result<Vec<RollItem>, GoalsError> {
    let RollPlan {
        items: plan_items,
        inserts,
    } = plan;
    let mut items = plan_items;
    for insert in &inserts {
        insert_objective(conn, &insert.objective)?;
        for key_result in &insert.key_results {
            insert_key_result(conn, key_result)?;
        }
    }
    for insert in &inserts {
        if let Some(parent_id) = insert.objective.parent_id {
            diesel::update(okr_objectives::table.find(insert.objective.id))
                .set(okr_objectives::parent_id.eq(Some(parent_id)))
                .execute(conn)
                .map_err(|error| GoalsError::Database(error.to_string()))?;
        }
    }
    for insert in &inserts {
        let written = period_store::insert_roll_link(
            conn,
            org_id,
            branch_id,
            insert.source_id,
            insert.objective.id,
            source_key,
            target_key,
            Some(actor),
        )?;
        if !written {
            // Another concurrent roll won the link: drop this duplicate so the
            // cycle never holds two copies of the same objective.
            diesel::delete(okr_objectives::table.find(insert.objective.id))
                .execute(conn)
                .map_err(|error| GoalsError::Database(error.to_string()))?;
            for item in items.iter_mut() {
                if item.objective_id == insert.source_id {
                    item.status = RollItemStatus::AlreadyCarried;
                    item.key_results = 0;
                    item.new_objective_id = Some(insert.objective.id);
                }
            }
            continue;
        }
        insert_activity(
            conn,
            ActivityDraft::new(
                ActivityContext::new(org_id, insert.objective.bot_id, branch_id, actor),
                OkrActivityType::ObjectiveCreated,
            )
            .objective(insert.objective.id)
            .new_value(objective_activity_value(&insert.objective))
            .metadata(serde_json::json!({
                "rolled_from": insert.source_id,
                "from_period": source_key,
                "to_period": target_key,
            })),
        )?;
    }
    Ok(items)
}

#[cfg(test)]
#[path = "period_roll_tests.rs"]
mod period_roll_tests;
