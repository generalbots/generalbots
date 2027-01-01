//! #4266 — licensed local MPP14 writer evaluation.
//!
//! The vendored `alterion-mpp-parser` 0.2.0 crate can generate a native
//! Microsoft Project OLE/CFB container from its own model. This module maps the
//! General Bots project model onto that model and produces candidate bytes for
//! verification only. It never advertises native save: the build flag
//! `MPP_NATIVE_WRITE_VERIFIED` stays false until a recorded Microsoft Project
//! desktop round trip exists.

use std::collections::{BTreeMap, HashSet};

use chrono::{NaiveDate, NaiveDateTime};
use uuid::Uuid;

use alterion_mpp_parser::{
    Accrual, Baseline as MppBaseline, Booking, Constraint, LinkKind, Plan, Predecessor,
    Properties, Resource as MppResource, Task as MppTask, BASELINE_COUNT,
};

use crate::types::*;

#[path = "mpp_writer_calendar.rs"]
mod calendar;
use super::mpp_writer_custom as custom;

use calendar::{build_calendar_set, resource_calendar_uid};
use custom::preserved_custom_fields;

fn day_start(date: NaiveDate) -> NaiveDateTime {
    date.and_hms_opt(8, 0, 0)
        .or_else(|| date.and_hms_opt(0, 0, 0))
        .unwrap_or_default()
}

fn day_finish(date: NaiveDate) -> NaiveDateTime {
    date.and_hms_opt(17, 0, 0)
        .or_else(|| date.and_hms_opt(0, 0, 0))
        .unwrap_or_default()
}

fn task_constraint(kind: TaskConstraintType) -> Constraint {
    match kind {
        TaskConstraintType::AsSoonAsPossible => Constraint::AsSoonAsPossible,
        TaskConstraintType::AsLateAsPossible => Constraint::AsLateAsPossible,
        TaskConstraintType::StartNoEarlierThan => Constraint::StartNoEarlierThan,
        TaskConstraintType::StartNoLaterThan => Constraint::StartNoLaterThan,
        TaskConstraintType::FinishNoEarlierThan => Constraint::FinishNoEarlierThan,
        TaskConstraintType::FinishNoLaterThan => Constraint::FinishNoLaterThan,
        TaskConstraintType::MustStartOn => Constraint::MustStartOn,
        TaskConstraintType::MustFinishOn => Constraint::MustFinishOn,
    }
}

fn actual_work_minutes(task: &ProjectTask) -> Option<i64> {
    if let Some(hours) = task.actual_hours {
        return Some((hours as f64 * 60.0).round() as i64);
    }
    if task.actual_work.is_empty() {
        return None;
    }
    let hours: f32 = task
        .actual_work
        .iter()
        .map(|entry| entry.hours.max(0.0))
        .sum();
    Some((hours as f64 * 60.0).round() as i64)
}

fn allocate_uid(raw: Option<i64>, fallback: usize, used: &mut HashSet<u32>) -> u32 {
    let mut candidate = raw
        .and_then(|value| u32::try_from(value).ok())
        .filter(|value| *value > 0)
        .unwrap_or(fallback as u32);
    while !used.insert(candidate) {
        candidate = candidate.saturating_add(1);
    }
    candidate
}

fn link_kind(kind: DependencyType) -> LinkKind {
    match kind {
        DependencyType::FinishToStart => LinkKind::FinishToStart,
        DependencyType::StartToStart => LinkKind::StartToStart,
        DependencyType::FinishToFinish => LinkKind::FinishToFinish,
        DependencyType::StartToFinish => LinkKind::StartToFinish,
    }
}

fn baseline_snapshots(
    project: &Project,
) -> BTreeMap<Uuid, [Option<MppBaseline>; BASELINE_COUNT]> {
    let mut out: BTreeMap<Uuid, [Option<MppBaseline>; BASELINE_COUNT]> = BTreeMap::new();
    for slot in &project.baselines {
        if slot.slot as usize >= BASELINE_COUNT {
            continue;
        }
        let Some(revision) = slot.latest() else {
            continue;
        };
        for task in &revision.tasks {
            let value = MppBaseline {
                start: Some(day_start(task.start_date)),
                finish: Some(day_finish(task.end_date)),
                duration_minutes: Some(
                    task.duration_working_minutes
                        .map(i64::from)
                        .unwrap_or_else(|| {
                            i64::from(task.duration_days) * 480
                        }),
                ),
                work_minutes: Some((task.work_hours as f64 * 60.0).round() as i64),
                cost: Some(task.cost),
            };
            out.entry(task.task_id)
        .or_insert_with(|| std::array::from_fn(|_| None))[slot.slot as usize] = Some(value);
        }
    }
    out
}

/// Build the alterion model and return a native MPP14 candidate as bytes.
/// Callers must still keep native save unadvertised until the desktop round
/// trip evidence is recorded; this function performs no publication.
pub fn candidate_copy(
    project: &Project,
    tasks: &[ProjectTask],
    resources: &[Resource],
    assignments: &[ResourceAssignment],
) -> Result<Vec<u8>, String> {
    let hours_per_day = if project.settings.hours_per_day > 0.0 {
        project.settings.hours_per_day as f64
    } else {
        8.0
    };
    let day_minutes = (hours_per_day * 60.0).round() as i64;
    let preserved_custom = preserved_custom_fields(project);

    let mut used_task_uids = HashSet::new();
    let mut task_uid_by_id: BTreeMap<Uuid, u32> = BTreeMap::new();
    let mut task_row_id_by_id: BTreeMap<Uuid, u32> = BTreeMap::new();
    for (index, task) in tasks.iter().enumerate() {
        let uid = allocate_uid(task.meta.source.source_uid, index + 1, &mut used_task_uids);
        task_uid_by_id.insert(task.id, uid);
        // Microsoft Project row IDs are sequential display positions, never
        // the unique ID. The project summary row occupies position 0, so real
        // rows start at 1 and keep the input order even when source UIDs are
        // nonconsecutive.
        task_row_id_by_id.insert(task.id, index as u32 + 1);
    }
    let mut used_resource_uids = HashSet::new();
    let mut resource_uid_by_id: BTreeMap<Uuid, u32> = BTreeMap::new();
    for (index, resource) in resources.iter().enumerate() {
        let uid = allocate_uid(
            resource.meta.source.source_uid,
            index + 1,
            &mut used_resource_uids,
        );
        resource_uid_by_id.insert(resource.id, uid);
    }
    let calendars = build_calendar_set(project, resources, &resource_uid_by_id)?;

    let task_baselines = baseline_snapshots(project);
    let assignment_work: BTreeMap<Uuid, (f32, f32)> = assignments
        .iter()
        .fold(BTreeMap::new(), |mut acc, assignment| {
            let entry = acc.entry(assignment.task_id).or_insert((0.0, 0.0));
            entry.0 += assignment.work_hours;
            entry.1 += assignment.cost as f32;
            acc
        });

    let mut mpp_tasks = Vec::with_capacity(tasks.len());
    for task in tasks {
        let uid = *task_uid_by_id.get(&task.id).unwrap_or(&1);
        let row_id = *task_row_id_by_id.get(&task.id).unwrap_or(&uid);
        let (start, finish, duration_minutes) = if task.is_milestone {
            let instant = task.meta.start_datetime.or(task.meta.end_datetime)
                .unwrap_or_else(|| day_start(task.start_date));
            (instant, instant, 0)
        } else {
            let start = task.meta.start_datetime.unwrap_or_else(|| day_start(task.start_date));
            let finish = task.meta.end_datetime.unwrap_or_else(|| day_finish(task.end_date));
            let duration = task.duration_working_minutes.map(i64::from)
                .unwrap_or_else(|| i64::from(task.duration_days.max(1)) * day_minutes);
            (start, finish, duration)
        };
        let predecessors = task
            .dependencies
            .iter()
            .filter_map(|dependency| {
                let uid = *task_uid_by_id.get(&dependency.predecessor_id)?;
                let lag_minutes = dependency
                    .lag_working_ticks
                    .map(|ticks| i64::from(ticks) / 10)
                    .unwrap_or_else(|| i64::from(dependency.lag_days) * day_minutes);
                Some(Predecessor {
                    uid,
                    kind: link_kind(dependency.dependency_type),
                    lag_minutes,
                })
            })
            .collect::<Vec<_>>();
        let (assign_hours, assign_cost) = assignment_work
            .get(&task.id)
            .copied()
            .unwrap_or((0.0, 0.0));
        let work_minutes = if assign_hours > 0.0 {
            Some((assign_hours as f64 * 60.0).round() as i64)
        } else {
            task.estimated_hours
                .map(|hours| (hours as f64 * 60.0).round() as i64)
        };
        let baselines = task_baselines
            .get(&task.id)
            .cloned()
            .unwrap_or_else(|| std::array::from_fn(|_| None));
        let custom = task
            .meta
            .source
            .source_uid
            .and_then(|source_uid| preserved_custom.tasks.get(&source_uid))
            .cloned()
            .unwrap_or_default();
        let is_manual = task.is_manual.unwrap_or(matches!(
            task.meta.task_mode,
            Some(TaskMode::Manual)
        ));
        mpp_tasks.push(MppTask {
            uid,
            id: Some(row_id),
            name: Some(task.name.clone()),
            notes: task.notes.clone(),
            outline_level: Some(task.outline_level.max(1)),
            is_summary: task.is_summary,
            is_milestone: task.is_milestone,
            start: Some(start),
            finish: Some(finish),
            duration_minutes: Some(duration_minutes),
            percent_complete: Some(task.percent_complete),
            constraint: task.meta.constraint_type.map(task_constraint),
            constraint_date: task.meta.constraint_date.map(day_start),
            deadline: task.meta.deadline.map(day_finish),
            predecessors,
            is_manual,
            work_minutes,
            actual_work_minutes: actual_work_minutes(task),
            cost: task.cost.or(if assign_cost > 0.0 {
                Some(f64::from(assign_cost))
            } else {
                None
            }),
            fixed_cost: task.fixed_cost,
            actual_start: task.actual_start.map(day_start),
            actual_finish: task.actual_finish.map(day_finish),
            baselines,
            custom,
            ..Default::default()
        });
    }

    let mpp_resources = resources
        .iter()
        .map(|resource| {
            let uid = *resource_uid_by_id.get(&resource.id).unwrap_or(&1);
            let max_units = if resource.max_units > 0.0 {
                resource.max_units as f64 / 100.0
            } else {
                1.0
            };
            let custom = resource
                .meta
                .source
                .source_uid
                .and_then(|source_uid| preserved_custom.resources.get(&source_uid))
                .cloned()
                .unwrap_or_default();
            MppResource {
                uid,
                name: Some(resource.name.clone()),
                standard_rate: resource.standard_rate,
                max_units: Some(max_units),
                overtime_rate: resource.overtime_rate,
                cost_per_use: resource.cost_per_use,
                calendar_uid: Some(resource_calendar_uid(&calendars, resource)),
                accrue_at: Some(Accrual::Prorated),
                custom,
                ..Default::default()
            }
        })
        .collect::<Vec<_>>();

    let bookings = assignments
        .iter()
        .filter_map(|assignment| {
            let task_uid = *task_uid_by_id.get(&assignment.task_id)?;
            let resource_uid = *resource_uid_by_id.get(&assignment.resource_id)?;
            let units = if assignment.units > 0.0 {
                assignment.units as f64 / 100.0
            } else {
                1.0
            };
            Some(Booking {
                task_uid,
                resource_uid,
                units: Some(units),
                work_minutes: if assignment.work_hours > 0.0 {
                    Some((assignment.work_hours as f64 * 60.0).round() as i64)
                } else {
                    None
                },
                cost: if assignment.cost != 0.0 {
                    Some(assignment.cost)
                } else {
                    None
                },
                ..Default::default()
            })
        })
        .collect::<Vec<_>>();

    let project_start = project
        .settings
        .project_start_datetime
        .unwrap_or_else(|| day_start(project.start_date));
    let project_finish = project
        .settings
        .project_finish_datetime
        .or_else(|| project.end_date.map(day_finish))
        .or_else(|| mpp_tasks.iter().filter_map(|task| task.finish).max());
    let (calendar_name, plan_calendars) = (calendars.project_name, calendars.calendars);
    let plan = Plan {
        properties: Properties {
            title: Some(project.name.clone()),
            author: Some("General Bots".to_string()),
            company: None,
            start: Some(project_start),
            finish: project_finish,
            minutes_per_day: Some(day_minutes),
            minutes_per_week: Some(day_minutes.saturating_mul(5)),
            calendar_name: Some(calendar_name),
        },
        tasks: mpp_tasks,
        resources: mpp_resources,
        bookings,
        calendars: plan_calendars,
        written_by: "Microsoft.Project 16.0".to_string(),
        warnings: Vec::new(),
    };
    let bytes = alterion_mpp_parser::to_bytes(&plan).map_err(|error| error.to_string())?;
    super::mpp_compat::finalize_mpp14(bytes, plan.bookings.len())
}

#[cfg(test)]
#[path = "mpp_writer_tests.rs"]
mod tests;
