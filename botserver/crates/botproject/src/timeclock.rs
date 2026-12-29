//! #4533 — pure Timeclock → Project daily-hours preview and apply planning.
//!
//! Minutes stay integral until this boundary. Confirmed allocations are
//! resolved only through explicit reviewer links; unassigned work stays in
//! Tasks. Every applied allocation keeps its allocation id and source revision
//! on the daily actual entry, so a replay is a no-op and a correction replaces
//! only that contribution while manual entries on the same date stay intact.

use std::collections::{BTreeMap, HashMap, HashSet};

use bottimeclock::allocation::{AllocationStatus, TimeclockAllocation};
use chrono::{DateTime, NaiveDate, Utc};
use uuid::Uuid;

use crate::timeclock_group::{process_timeclock_groups, GroupInput};
use crate::timeclock_types::{
    TimeclockAppliedRecord, TimeclockConflict, TimeclockPreview, TimeclockUnassignedRow,
};
use crate::tracking::TrackingIssue;
use crate::types::{DailyActualWork, Project, ProjectTask, TaskType};

/// Evaluation result consumed by both the read preview and durable apply.
#[derive(Debug, Clone)]
pub struct TimeclockEvaluation {
    pub preview: TimeclockPreview,
    pub updates: Vec<ProjectTask>,
    pub issues: Vec<TrackingIssue>,
    pub changed: bool,
    pub applied_count: usize,
    pub skipped_count: usize,
}

pub(super) fn issue(field: &str, message: impl Into<String>) -> TrackingIssue {
    TrackingIssue {
        field: field.to_string(),
        message: message.into(),
    }
}

pub(super) fn conflict(
    code: &str,
    workday: Option<NaiveDate>,
    activity_id: Option<Uuid>,
    source_task_id: Option<Uuid>,
    message: impl Into<String>,
) -> TimeclockConflict {
    TimeclockConflict {
        code: code.to_string(),
        workday,
        activity_id,
        source_task_id,
        message: message.into(),
    }
}

pub(super) fn eligible_activity(task: &ProjectTask) -> bool {
    !task.is_summary
        && !task.is_milestone
        && !matches!(task.task_type, TaskType::Summary | TaskType::Milestone)
}

pub(super) fn same_hours(left: f32, right: f32) -> bool {
    (left - right).abs() < 0.001
}

pub(super) fn source_entries<'a>(
    task: &'a ProjectTask,
    allocation_id: Uuid,
) -> Vec<&'a DailyActualWork> {
    task.actual_work
        .iter()
        .filter(|entry| entry.source_allocation_id == Some(allocation_id))
        .collect()
}

pub(super) fn prior_entry_reconciles(
    task: &ProjectTask,
    record: &TimeclockAppliedRecord,
) -> bool {
    let entries = source_entries(task, record.allocation_id);
    if record.minutes == 0 {
        return entries.is_empty();
    }
    entries.len() == 1
        && entries[0].date == record.workday
        && same_hours(
            entries[0].hours,
            bottimeclock::allocation::minutes_to_hours(record.minutes),
        )
        && entries[0].source_revision == Some(record.revision)
        && entries[0].source_task_id == Some(record.source_task_id)
}

pub(super) fn upsert_applied_record(
    task: &mut ProjectTask,
    record: TimeclockAppliedRecord,
) {
    task.meta
        .timeclock_applied
        .retain(|current| current.allocation_id != record.allocation_id);
    task.meta.timeclock_applied.push(record);
}

/// Inputs for one pure preview/apply evaluation.
pub struct TimeclockEvaluateInput<'a> {
    pub project: &'a Project,
    pub tasks: &'a [ProjectTask],
    pub allocations: &'a [TimeclockAllocation],
    pub status_date: Option<NaiveDate>,
    pub filter_workday: Option<NaiveDate>,
    pub can_review: bool,
    pub actor: Option<Uuid>,
    pub now: DateTime<Utc>,
}

/// Builds the preview and (when valid) the exact task updates for applying
/// confirmed allocations. Validation and reconciliation issues leave `updates`
/// empty so the caller cannot persist a partial apply.
pub fn evaluate_timeclock(input: TimeclockEvaluateInput<'_>) -> TimeclockEvaluation {
    let TimeclockEvaluateInput {
        project,
        tasks,
        allocations,
        status_date,
        filter_workday,
        can_review,
        actor,
        now,
    } = input;
    let tasks_by_id: HashMap<Uuid, &ProjectTask> =
        tasks.iter().map(|task| (task.id, task)).collect();
    let mut active_links: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for task in tasks {
        for link in &task.meta.timeclock_links {
            if link.active && link.activity_id == task.id {
                active_links
                    .entry(link.source_task_id)
                    .or_default()
                    .push(task.id);
            }
        }
    }

    let mut ledger_locations: HashMap<Uuid, Vec<(Uuid, TimeclockAppliedRecord)>> =
        HashMap::new();
    let mut entry_locations: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for task in tasks {
        for record in &task.meta.timeclock_applied {
            ledger_locations
                .entry(record.allocation_id)
                .or_default()
                .push((task.id, record.clone()));
        }
        for entry in &task.actual_work {
            if let Some(allocation_id) = entry.source_allocation_id {
                let locations = entry_locations.entry(allocation_id).or_default();
                if !locations.contains(&task.id) {
                    locations.push(task.id);
                }
            }
        }
    }

    let mut conflicts: Vec<TimeclockConflict> = Vec::new();
    let mut issues: Vec<TrackingIssue> = Vec::new();
    let mut unassigned: Vec<TimeclockUnassignedRow> = Vec::new();
    let mut groups: BTreeMap<(Uuid, NaiveDate), Vec<TimeclockAllocation>> = BTreeMap::new();
    let mut seen_allocations: HashSet<Uuid> = HashSet::new();

    for allocation in allocations {
        if filter_workday.is_some_and(|day| allocation.workday != day) {
            continue;
        }
        if allocation.status != AllocationStatus::Confirmed {
            continue;
        }
        if allocation.id.is_nil() || !seen_allocations.insert(allocation.id) {
            let code = if allocation.id.is_nil() {
                "invalid_allocation"
            } else {
                "duplicate_source_allocation"
            };
            let message = if allocation.id.is_nil() {
                "A Timeclock allocation has no identity and was skipped."
            } else {
                "The same Timeclock allocation was supplied twice and was skipped."
            };
            conflicts.push(conflict(
                code,
                Some(allocation.workday),
                None,
                Some(allocation.source_task_id),
                message,
            ));
            issues.push(issue("timeclock_source", message));
            continue;
        }
        let links = active_links
            .get(&allocation.source_task_id)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        match links {
            [] => {
                unassigned.push(TimeclockUnassignedRow {
                    source_task_id: allocation.source_task_id,
                    workday: allocation.workday,
                    minutes: allocation.minutes,
                    revision: allocation.revision,
                });
            }
            [activity_id] => {
                let Some(activity) = tasks_by_id.get(activity_id) else {
                    let message =
                        "The linked Project activity no longer exists; confirm a new link before applying.";
                    conflicts.push(conflict(
                        "linked_activity_missing",
                        Some(allocation.workday),
                        Some(*activity_id),
                        Some(allocation.source_task_id),
                        message,
                    ));
                    issues.push(issue("timeclock_link", message));
                    continue;
                };
                if !eligible_activity(activity) {
                    let message =
                        "The linked Project row is a summary or milestone and cannot receive daily hours.";
                    conflicts.push(conflict(
                        "ineligible_activity",
                        Some(allocation.workday),
                        Some(*activity_id),
                        Some(allocation.source_task_id),
                        message,
                    ));
                    issues.push(issue("timeclock_link", message));
                    continue;
                }
                groups
                    .entry((*activity_id, allocation.workday))
                    .or_default()
                    .push(allocation.clone());
            }
            _ => {
                let message =
                    "The Tasks record is actively linked to more than one Project activity; confirm one link.";
                conflicts.push(conflict(
                    "ambiguous_source_link",
                    Some(allocation.workday),
                    None,
                    Some(allocation.source_task_id),
                    message,
                ));
                issues.push(issue("timeclock_link", message));
            }
        }
    }

    // A withdrawn last allocation leaves no incoming group. Include previously
    // applied days so the same stale-contribution check still runs.
    for task in tasks {
        for record in &task.meta.timeclock_applied {
            if filter_workday.is_none_or(|day| day == record.workday) {
                groups.entry((task.id, record.workday)).or_default();
            }
        }
    }
    let outcome = process_timeclock_groups(
        GroupInput {
            project,
            tasks_by_id: &tasks_by_id,
            ledger_locations: &ledger_locations,
            entry_locations: &entry_locations,
            groups: &groups,
            status_date,
            actor,
            now,
        },
        conflicts,
        issues,
    );
    unassigned.sort_by(|left, right| {
        left.workday
            .cmp(&right.workday)
            .then_with(|| left.source_task_id.cmp(&right.source_task_id))
    });
    let mut updates = outcome.updates;
    let changed = !updates.is_empty() && outcome.issues.is_empty();
    if !changed {
        updates.clear();
    }
    let preview = TimeclockPreview {
        project_id: project.id,
        revision: project.revision,
        status_date,
        can_review,
        rows: if can_review {
            outcome.rows
        } else {
            outcome
                .rows
                .into_iter()
                .filter(|row| row.status != "conflict")
                .collect()
        },
        unassigned: if can_review {
            unassigned
        } else {
            Vec::new()
        },
        conflicts: if can_review {
            outcome.conflicts
        } else {
            Vec::new()
        },
        issues: if can_review {
            outcome.issues.clone()
        } else {
            Vec::new()
        },
    };
    let issues_empty = outcome.issues.is_empty();
    TimeclockEvaluation {
        preview,
        updates,
        issues: outcome.issues,
        changed,
        applied_count: if changed { outcome.applied_count } else { 0 },
        skipped_count: if issues_empty {
            outcome.skipped_count
        } else {
            0
        },
    }
}
