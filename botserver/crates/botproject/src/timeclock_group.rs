//! #4533 — per-activity/workday evaluation of confirmed Timeclock allocations.

use std::collections::{BTreeMap, HashMap, HashSet};

use bottimeclock::allocation::{minutes_to_hours, TimeclockAllocation};
use chrono::{DateTime, NaiveDate, Utc};
use uuid::Uuid;

use crate::timeclock::{
    conflict, issue, prior_entry_reconciles, source_entries, upsert_applied_record,
};
use crate::timeclock_types::{
    TimeclockAppliedRecord, TimeclockConflict, TimeclockPreviewRow,
};
use crate::tracking::TrackingIssue;
use crate::types::{DailyActualWork, Project, ProjectTask};

pub(super) struct GroupInput<'a, 'b> {
    pub project: &'a Project,
    pub tasks_by_id: &'a HashMap<Uuid, &'b ProjectTask>,
    pub ledger_locations: &'a HashMap<Uuid, Vec<(Uuid, TimeclockAppliedRecord)>>,
    pub entry_locations: &'a HashMap<Uuid, Vec<Uuid>>,
    pub groups: &'a BTreeMap<(Uuid, NaiveDate), Vec<TimeclockAllocation>>,
    pub status_date: Option<NaiveDate>,
    pub actor: Option<Uuid>,
    pub now: DateTime<Utc>,
}

pub(super) struct GroupOutcome {
    pub rows: Vec<TimeclockPreviewRow>,
    pub updates: Vec<ProjectTask>,
    pub conflicts: Vec<TimeclockConflict>,
    pub issues: Vec<TrackingIssue>,
    pub applied_count: usize,
    pub skipped_count: usize,
}

pub(super) fn process_timeclock_groups(
    input: GroupInput<'_, '_>,
    mut conflicts: Vec<TimeclockConflict>,
    mut issues: Vec<TrackingIssue>,
) -> GroupOutcome {
    let GroupInput {
        project,
        tasks_by_id,
        ledger_locations,
        entry_locations,
        groups,
        status_date,
        actor,
        now,
    } = input;
    let mut updated_tasks: HashMap<Uuid, ProjectTask> = HashMap::new();
    let mut changed_tasks: HashSet<Uuid> = HashSet::new();
    let mut preview_rows: Vec<TimeclockPreviewRow> = Vec::new();
    let mut applied_count = 0usize;
    let mut skipped_count = 0usize;

    for ((activity_id, workday), group) in groups {
        let Some(original_task) = tasks_by_id.get(activity_id) else {
            continue;
        };
        let task = updated_tasks
            .entry(*activity_id)
            .or_insert_with(|| (**original_task).clone());

        let prior_day_entries: Vec<DailyActualWork> = task
            .actual_work
            .iter()
            .filter(|entry| entry.date == *workday)
            .cloned()
            .collect();
        let current_hours: f32 = prior_day_entries
            .iter()
            .map(|entry| entry.hours.max(0.0))
            .sum();
        let applied_hours: f32 = prior_day_entries
            .iter()
            .filter(|entry| entry.is_timeclock_source())
            .map(|entry| entry.hours.max(0.0))
            .sum();
        let manual_hours: f32 = prior_day_entries
            .iter()
            .filter(|entry| !entry.is_timeclock_source())
            .map(|entry| entry.hours.max(0.0))
            .sum();
        let confirmed_minutes: u32 = group.iter().map(|item| item.minutes).sum();
        let confirmed_hours = minutes_to_hours(confirmed_minutes);
        let worker_count = group
            .iter()
            .map(|item| item.employee_id)
            .collect::<HashSet<_>>()
            .len();

        let mut row_changed = false;
        let mut row_conflict = false;
        let incoming_ids: HashSet<Uuid> = group.iter().map(|item| item.id).collect();

        for record in task.meta.timeclock_applied.iter().filter(|record| {
            record.workday == *workday && !incoming_ids.contains(&record.allocation_id)
        }) {
            let message = format!(
                "Previously applied Timeclock contribution on {workday} has no confirmed allocation now; review before changing the total."
            );
            conflicts.push(conflict(
                "stale_applied_contribution",
                Some(*workday),
                Some(*activity_id),
                Some(record.source_task_id),
                message.clone(),
            ));
            issues.push(issue("timeclock_conflict", message));
            row_conflict = true;
        }
        for entry in prior_day_entries
            .iter()
            .filter(|entry| entry.is_timeclock_source())
        {
            if let Some(allocation_id) = entry.source_allocation_id {
                if !incoming_ids.contains(&allocation_id)
                    && !ledger_locations.contains_key(&allocation_id)
                {
                    let message = format!(
                        "The existing Timeclock entry on {workday} has no applied revision and cannot be reconciled automatically."
                    );
                    conflicts.push(conflict(
                        "unreconciled_previous_total",
                        Some(*workday),
                        Some(*activity_id),
                        entry.source_task_id,
                        message.clone(),
                    ));
                    issues.push(issue("timeclock_conflict", message));
                    row_conflict = true;
                }
            }
        }

        for allocation in group {
            let ledger = ledger_locations.get(&allocation.id);
            match ledger {
                Some(locations) if locations.len() > 1 => {
                    let message = "The allocation has duplicate applied revisions; review before changing it.";
                    conflicts.push(conflict(
                        "duplicate_applied_record",
                        Some(*workday),
                        Some(*activity_id),
                        Some(allocation.source_task_id),
                        message,
                    ));
                    issues.push(issue("timeclock_conflict", message));
                    row_conflict = true;
                    continue;
                }
                Some(locations)
                    if locations
                        .first()
                        .is_some_and(|(task_id, _)| *task_id != *activity_id) =>
                {
                    let message = "The support link changed after this allocation was applied; review the historical contribution before applying it to another activity.";
                    conflicts.push(conflict(
                        "link_changed_after_apply",
                        Some(*workday),
                        Some(*activity_id),
                        Some(allocation.source_task_id),
                        message,
                    ));
                    issues.push(issue("timeclock_conflict", message));
                    row_conflict = true;
                    continue;
                }
                Some(locations) if locations.len() == 1 => {
                    let Some((_, record)) = locations.first() else {
                        continue;
                    };
                    if allocation.revision < record.revision {
                        let message = "An older allocation revision arrived after a newer one; refresh Timeclock before applying.";
                        conflicts.push(conflict(
                            "stale_source_revision",
                            Some(*workday),
                            Some(*activity_id),
                            Some(allocation.source_task_id),
                            message,
                        ));
                        issues.push(issue("timeclock_conflict", message));
                        row_conflict = true;
                        continue;
                    }
                    if allocation.revision == record.revision {
                        if allocation.minutes != record.minutes || record.workday != *workday {
                            let message = "The allocation revision was reused with different minutes or workday; review before applying.";
                            conflicts.push(conflict(
                                "source_revision_mismatch",
                                Some(*workday),
                                Some(*activity_id),
                                Some(allocation.source_task_id),
                                message,
                            ));
                            issues.push(issue("timeclock_conflict", message));
                            row_conflict = true;
                            continue;
                        }
                        if !prior_entry_reconciles(task, record) {
                            let message = format!(
                                "The stored Timeclock entry on {workday} no longer matches its applied revision; review before changing the total."
                            );
                            conflicts.push(conflict(
                                "unreconciled_previous_total",
                                Some(*workday),
                                Some(*activity_id),
                                Some(allocation.source_task_id),
                                message.clone(),
                            ));
                            issues.push(issue("timeclock_conflict", message));
                            row_conflict = true;
                            continue;
                        }
                        skipped_count += 1;
                        continue;
                    }
                    if !prior_entry_reconciles(task, record) {
                        let message = "The previous Timeclock contribution cannot be reconciled with its applied revision; review before replacing it.";
                        conflicts.push(conflict(
                            "unreconciled_previous_total",
                            Some(*workday),
                            Some(*activity_id),
                            Some(allocation.source_task_id),
                            message,
                        ));
                        issues.push(issue("timeclock_conflict", message));
                        row_conflict = true;
                        continue;
                    }
                    task.actual_work
                        .retain(|entry| entry.source_allocation_id != Some(allocation.id));
                    if allocation.minutes > 0 {
                        task.actual_work.push(DailyActualWork::from_timeclock(
                            *workday,
                            minutes_to_hours(allocation.minutes),
                            allocation.id,
                            allocation.source_task_id,
                            allocation.revision,
                        ));
                    }
                    upsert_applied_record(
                        task,
                        TimeclockAppliedRecord {
                            allocation_id: allocation.id,
                            source_task_id: allocation.source_task_id,
                            workday: *workday,
                            minutes: allocation.minutes,
                            revision: allocation.revision,
                            applied_revision: project.revision.saturating_add(1),
                            applied_by: actor,
                            applied_at: now,
                        },
                    );
                    row_changed = true;
                    applied_count += 1;
                }
                _ => {
                    let elsewhere = entry_locations
                        .get(&allocation.id)
                        .map(|locations| {
                            locations
                                .iter()
                                .any(|task_id| *task_id != *activity_id)
                        })
                        .unwrap_or(false)
                        || !source_entries(task, allocation.id).is_empty();
                    if elsewhere {
                        let message = "A Timeclock entry exists without a matching applied revision; review before changing the total.";
                        conflicts.push(conflict(
                            "unreconciled_previous_total",
                            Some(*workday),
                            Some(*activity_id),
                            Some(allocation.source_task_id),
                            message,
                        ));
                        issues.push(issue("timeclock_conflict", message));
                        row_conflict = true;
                        continue;
                    }
                    if allocation.minutes > 0 {
                        task.actual_work.push(DailyActualWork::from_timeclock(
                            *workday,
                            minutes_to_hours(allocation.minutes),
                            allocation.id,
                            allocation.source_task_id,
                            allocation.revision,
                        ));
                    }
                    upsert_applied_record(
                        task,
                        TimeclockAppliedRecord {
                            allocation_id: allocation.id,
                            source_task_id: allocation.source_task_id,
                            workday: *workday,
                            minutes: allocation.minutes,
                            revision: allocation.revision,
                            applied_revision: project.revision.saturating_add(1),
                            applied_by: actor,
                            applied_at: now,
                        },
                    );
                    row_changed = true;
                    applied_count += 1;
                }
            }
        }

        if row_changed && confirmed_minutes > 0 {
            match status_date {
                None => {
                    let message = format!(
                        "Set a project status date on or after {workday} before applying Timeclock hours."
                    );
                    issues.push(issue("status_date", message));
                }
                Some(status) => {
                    if *workday > status {
                        let message = format!(
                            "Timeclock work on {workday} is after the status date {status}; choose a later status date or exclude this workday."
                        );
                        issues.push(issue("status_date", message));
                    }
                    if let Some(actual_start) = task.actual_start {
                        if actual_start > status {
                            let message = format!(
                                "Actual start {actual_start} on {} is after the status date {status}.",
                                task.name
                            );
                            issues.push(issue("actual_start", message));
                        }
                    }
                }
            }
            if task.actual_start.is_none() {
                let message = format!(
                    "Set an actual start date on {} before applying Timeclock hours for {workday}.",
                    task.name
                );
                issues.push(issue("actual_start", message));
            }
        }

        if row_changed {
            changed_tasks.insert(*activity_id);
        }
        let status = if row_conflict {
            "conflict"
        } else if row_changed {
            "ready"
        } else {
            "no_change"
        };
        preview_rows.push(TimeclockPreviewRow {
            workday: *workday,
            activity_id: *activity_id,
            activity_name: task.name.clone(),
            activity_wbs: task.wbs.clone(),
            current_hours,
            applied_hours,
            confirmed_hours,
            confirmed_minutes,
            proposed_total_hours: manual_hours + confirmed_hours,
            allocation_count: group.len(),
            worker_count,
            status: status.to_string(),
        });
    }

    for task_id in &changed_tasks {
        if let Some(task) = updated_tasks.get_mut(task_id) {
            let total: f32 = task
                .actual_work
                .iter()
                .map(|entry| entry.hours.max(0.0))
                .sum();
            task.actual_hours = Some(total);
            task.updated_at = now;
        }
    }
    preview_rows.sort_by(|left, right| {
        left.workday
            .cmp(&right.workday)
            .then_with(|| left.activity_wbs.cmp(&right.activity_wbs))
            .then_with(|| left.activity_name.cmp(&right.activity_name))
            .then_with(|| left.activity_id.cmp(&right.activity_id))
    });
    let mut updates: Vec<ProjectTask> = updated_tasks
        .into_iter()
        .filter(|(task_id, _)| changed_tasks.contains(task_id))
        .map(|(_, task)| task)
        .collect();
    updates.sort_by_key(|task| task.id.to_string());
    GroupOutcome {
        rows: preview_rows,
        updates,
        conflicts,
        issues,
        applied_count,
        skipped_count,
    }
}
