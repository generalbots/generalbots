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
    Accrual, Baseline as MppBaseline, Booking, Calendar, CalendarDay, LinkKind, Plan,
    Predecessor, Properties, Resource as MppResource, Shift, Task as MppTask, BASELINE_COUNT,
};

use crate::types::*;

fn day_start(date: NaiveDate) -> NaiveDateTime {
    date.and_hms_opt(8, 0, 0)
        .unwrap_or_else(|| date.and_hms_opt(0, 0, 0).expect("midnight is valid"))
}

fn day_finish(date: NaiveDate) -> NaiveDateTime {
    date.and_hms_opt(17, 0, 0)
        .unwrap_or_else(|| date.and_hms_opt(0, 0, 0).expect("midnight is valid"))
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

fn calendar_days(settings: &ProjectSettings) -> [CalendarDay; 7] {
    let working = if settings.working_days.is_empty() {
        vec![
            crate::types::Weekday::Monday,
            crate::types::Weekday::Tuesday,
            crate::types::Weekday::Wednesday,
            crate::types::Weekday::Thursday,
            crate::types::Weekday::Friday,
        ]
    } else {
        settings.working_days.clone()
    };
    let shifts = vec![
        Shift {
            start_minutes: 8 * 60,
            end_minutes: 12 * 60,
        },
        Shift {
            start_minutes: 13 * 60,
            end_minutes: 17 * 60,
        },
    ];
    let mut days = std::array::from_fn(|_| CalendarDay::NonWorking);
    for weekday in working {
        let index = match weekday {
            crate::types::Weekday::Sunday => 0,
            crate::types::Weekday::Monday => 1,
            crate::types::Weekday::Tuesday => 2,
            crate::types::Weekday::Wednesday => 3,
            crate::types::Weekday::Thursday => 4,
            crate::types::Weekday::Friday => 5,
            crate::types::Weekday::Saturday => 6,
        };
        days[index] = CalendarDay::Working(shifts.clone());
    }
    days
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

    let mut used_task_uids = HashSet::new();
    let mut task_uid_by_id: BTreeMap<Uuid, u32> = BTreeMap::new();
    for (index, task) in tasks.iter().enumerate() {
        let uid = allocate_uid(task.meta.source.source_uid, index + 1, &mut used_task_uids);
        task_uid_by_id.insert(task.id, uid);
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
        let start = task
            .meta
            .start_datetime
            .unwrap_or_else(|| day_start(task.start_date));
        let finish = if task.is_milestone {
            task.meta
                .end_datetime
                .unwrap_or_else(|| day_finish(task.end_date))
        } else {
            task.meta
                .end_datetime
                .unwrap_or_else(|| day_finish(task.end_date))
        };
        let duration_minutes = task
            .duration_working_minutes
            .map(i64::from)
            .unwrap_or_else(|| {
                if task.is_milestone {
                    0
                } else {
                    i64::from(task.duration_days.max(1)) * day_minutes
                }
            });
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
        let actual_work_minutes = task.actual_hours.map(|hours| (hours as f64 * 60.0).round() as i64);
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
        mpp_tasks.push(MppTask {
            uid,
            id: Some(uid),
            name: Some(task.name.clone()),
            notes: task.notes.clone(),
            outline_level: Some(task.outline_level.max(1)),
            is_summary: task.is_summary,
            is_milestone: task.is_milestone,
            start: Some(start),
            finish: Some(finish),
            duration_minutes: Some(duration_minutes),
            percent_complete: Some(task.percent_complete),
            predecessors,
            is_manual: task.is_manual.unwrap_or(false),
            work_minutes,
            actual_work_minutes,
            cost: task.cost.or(if assign_cost > 0.0 {
                Some(f64::from(assign_cost))
            } else {
                None
            }),
            fixed_cost: task.fixed_cost,
            actual_start: task.actual_start.map(day_start),
            actual_finish: task.actual_finish.map(day_finish),
            baselines,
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
            MppResource {
                uid,
                name: Some(resource.name.clone()),
                standard_rate: resource.standard_rate,
                max_units: Some(max_units),
                overtime_rate: resource.overtime_rate,
                cost_per_use: resource.cost_per_use,
                calendar_uid: Some(1),
                accrue_at: Some(Accrual::Prorated),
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
    let plan = Plan {
        properties: Properties {
            title: Some(project.name.clone()),
            author: Some("General Bots".to_string()),
            company: None,
            start: Some(project_start),
            finish: project_finish,
            minutes_per_day: Some(day_minutes),
            minutes_per_week: Some(day_minutes.saturating_mul(5)),
            calendar_name: Some("Standard".to_string()),
        },
        tasks: mpp_tasks,
        resources: mpp_resources,
        bookings,
        calendars: vec![Calendar {
            uid: 1,
            name: Some("Standard".to_string()),
            base_uid: None,
            resource_uid: None,
            days: calendar_days(&project.settings),
            exceptions: Vec::new(),
            work_weeks: Vec::new(),
        }],
        written_by: "Microsoft.Project 16.0".to_string(),
        warnings: Vec::new(),
    };
    let bytes = alterion_mpp_parser::to_bytes(&plan).map_err(|error| error.to_string())?;
    super::mpp_compat::finalize_mpp14(bytes, plan.bookings.len())
}

#[cfg(test)]
#[path = "mpp_writer_tests.rs"]
mod tests;
