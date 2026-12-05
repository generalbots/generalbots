//! The pure plan of a cycle rollover (#3250).
//!
//! Given the source objectives (with their key results), the per-objective
//! opt-in flags, an optional explicit selection and the links a previous roll
//! already wrote, this module decides one typed line per objective and builds
//! the rows to insert. Nothing here touches a database, so the reset policy and
//! idempotency are executed by tests.
//!
//! Reset policy (never silent): a carried objective starts as `draft` with 0
//! progress, its key results start at their `start_value` and `not_started`,
//! and a due date moves with the period by the same day delta. Source rows are
//! never read into the write path, so history stays intact.

use chrono::{DateTime, NaiveDate};
use std::collections::HashMap;

use super::period_rule::shift;
use super::*;

/// One source objective with its key results.
#[derive(Debug, Clone)]
pub(crate) struct RollSource {
    pub(crate) objective: ObjectiveRecord,
    pub(crate) key_results: Vec<KeyResultRecord>,
}

/// A new objective and the key results that travel with it.
#[derive(Debug, Clone)]
pub(crate) struct PlannedObjective {
    pub(crate) source_id: Uuid,
    pub(crate) objective: ObjectiveRecord,
    pub(crate) key_results: Vec<KeyResultRecord>,
}

/// The full plan: every source objective gets exactly one typed line.
#[derive(Debug, Clone)]
pub(crate) struct RollPlan {
    pub(crate) items: Vec<RollItem>,
    pub(crate) inserts: Vec<PlannedObjective>,
}

/// Build the plan for one rollover.
pub(crate) fn plan_roll(
    sources: &[RollSource],
    carry: &HashMap<Uuid, bool>,
    explicit: Option<&[Uuid]>,
    existing: &HashMap<Uuid, Uuid>,
    target_key: &str,
    target_start: NaiveDate,
    target_end: NaiveDate,
    now: DateTime<Utc>,
) -> RollPlan {
    let selected: Option<Vec<Uuid>> = explicit.map(<[Uuid]>::to_vec);
    let is_selected = |objective_id: Uuid| match &selected {
        Some(ids) => ids.contains(&objective_id),
        None => carry.get(&objective_id).copied().unwrap_or(false),
    };

    // The source id of every objective that will be carried, so a child can
    // point at the copy of its parent instead of losing the alignment.
    let mut mapping: HashMap<Uuid, Uuid> = existing.clone();
    for source in sources {
        let objective = &source.objective;
        if existing.contains_key(&objective.id) {
            continue;
        }
        if objective.archived_at.is_none() && is_selected(objective.id) {
            mapping.insert(objective.id, Uuid::new_v4());
        }
    }

    let mut items = Vec::with_capacity(sources.len());
    let mut inserts = Vec::new();

    for source in sources {
        let objective = &source.objective;
        if let Some(target_id) = existing.get(&objective.id) {
            items.push(RollItem {
                objective_id: objective.id,
                title: objective.title.clone(),
                status: RollItemStatus::AlreadyCarried,
                new_objective_id: Some(*target_id),
                key_results: 0,
            });
            continue;
        }
        if objective.archived_at.is_some() {
            items.push(skipped(
                objective,
                RollItemStatus::SkippedArchived,
            ));
            continue;
        }
        if !is_selected(objective.id) {
            items.push(skipped(
                objective,
                RollItemStatus::SkippedNotOptedIn,
            ));
            continue;
        }
        let new_id = mapping
            .get(&objective.id)
            .copied()
            .unwrap_or_else(Uuid::new_v4);
        let parent_id = objective
            .parent_id
            .and_then(|parent_id| mapping.get(&parent_id).copied());
        let delta = match objective.period_start {
            Some(source_start) => target_start.signed_duration_since(source_start).num_days(),
            None => 0,
        };
        let new_objective = build_objective(
            objective,
            new_id,
            parent_id,
            target_key,
            target_start,
            target_end,
            now,
        );
        let key_results: Vec<KeyResultRecord> = source
            .key_results
            .iter()
            .map(|key_result| build_key_result(key_result, new_id, delta, now))
            .collect();
        items.push(RollItem {
            objective_id: objective.id,
            title: objective.title.clone(),
            status: RollItemStatus::Carried,
            new_objective_id: Some(new_id),
            key_results: key_results.len(),
        });
        inserts.push(PlannedObjective {
            source_id: objective.id,
            objective: new_objective,
            key_results,
        });
    }

    RollPlan { items, inserts }
}

fn skipped(objective: &ObjectiveRecord, status: RollItemStatus) -> RollItem {
    RollItem {
        objective_id: objective.id,
        title: objective.title.clone(),
        status,
        new_objective_id: None,
        key_results: 0,
    }
}

fn build_objective(
    source: &ObjectiveRecord,
    id: Uuid,
    parent_id: Option<Uuid>,
    target_key: &str,
    target_start: NaiveDate,
    target_end: NaiveDate,
    now: DateTime<Utc>,
) -> ObjectiveRecord {
    ObjectiveRecord {
        id,
        org_id: source.org_id,
        bot_id: source.bot_id,
        owner_id: source.owner_id,
        parent_id,
        title: source.title.clone(),
        description: source.description.clone(),
        period: target_key.to_string(),
        period_start: Some(target_start),
        period_end: Some(target_end),
        status: "draft".to_string(),
        progress: BigDecimal::from(0),
        visibility: source.visibility.clone(),
        weight: source.weight.clone(),
        tags: source.tags.clone(),
        created_at: now,
        updated_at: now,
        branch_id: source.branch_id,
        archived_at: None,
        level: source.level.clone(),
        department_id: source.department_id,
        team_id: source.team_id,
    }
}

fn build_key_result(
    source: &KeyResultRecord,
    objective_id: Uuid,
    delta_days: i64,
    now: DateTime<Utc>,
) -> KeyResultRecord {
    KeyResultRecord {
        id: Uuid::new_v4(),
        org_id: source.org_id,
        bot_id: source.bot_id,
        objective_id,
        owner_id: source.owner_id,
        title: source.title.clone(),
        description: source.description.clone(),
        metric_type: source.metric_type.clone(),
        start_value: source.start_value.clone(),
        target_value: source.target_value.clone(),
        // The new cycle starts where the old one started, never where it ended.
        current_value: source.start_value.clone(),
        unit: source.unit.clone(),
        weight: source.weight.clone(),
        status: "not_started".to_string(),
        due_date: source.due_date.map(|due| shift(due, delta_days)),
        scoring_type: source.scoring_type.clone(),
        created_at: now,
        updated_at: now,
        branch_id: source.branch_id,
    }
}

#[cfg(test)]
#[path = "period_roll_plan_tests.rs"]
mod period_roll_plan_tests;
