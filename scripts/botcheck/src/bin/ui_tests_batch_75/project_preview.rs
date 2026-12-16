use crate::project_calendar::Calendar;
use crate::project_schedule::{
    duration_of, normalize_type, schedule, task_name, ScheduledTask, ScheduleResult,
};
use crate::project_simulation::{create_calendar, simulate};
use crate::project_types::{
    Assignment, LoadSummary, MilestoneDiff, MilestonePoint, Model, MoveInfo, MoveRequest, Options,
    Preview, PreviewLoad, Resource, Task, TaskDescription, TaskDiff, Violation,
};
use crate::support::{date_from_day, parse_day, round2};

fn describe(row: Option<&ScheduledTask>) -> Option<TaskDescription> {
    row.map(|value| TaskDescription {
        early_start: value.early_start_date(),
        early_finish: value.early_finish_date(),
        total_float: value.total_float,
        free_float: value.free_float,
        is_critical: value.is_critical,
    })
}

fn milestone_for(
    result: &ScheduleResult,
    tasks: &[Task],
    milestone_id: Option<&str>,
) -> MilestonePoint {
    let wanted = milestone_id.unwrap_or("");
    let mut chosen: Option<(String, String, i64)> = None;
    for task in tasks {
        if !wanted.is_empty() && task.id != wanted {
            continue;
        }
        if wanted.is_empty() && !task.is_milestone {
            continue;
        }
        if let Some(row) = result.tasks.get(&task.id) {
            let replace = match &chosen {
                None => true,
                Some((_, _, early)) => row.early_start > *early,
            };
            if replace {
                chosen = Some((task.id.clone(), task_name(task), row.early_start));
            }
        }
    }
    match chosen {
        Some((id, name, early)) => MilestonePoint {
            id: Some(id),
            name: Some(name),
            date: date_from_day(early),
        },
        None => MilestonePoint {
            id: None,
            name: None,
            date: date_from_day(result.project_end),
        },
    }
}

fn shift_assignment(assignment: &Assignment, calendar: &Calendar, delta: i64) -> Assignment {
    let mut copy = assignment.clone();
    if let Some(start) = parse_day(&assignment.start_date) {
        copy.start_date = date_from_day(calendar.shift(start, delta));
    }
    if let Some(end) = parse_day(&assignment.end_date) {
        copy.end_date = date_from_day(calendar.shift(end, delta));
    }
    copy
}

fn load_on(model: &Model, days: &[i64], resource_ids: &[String]) -> LoadSummary {
    let mut total = 0.0;
    for row in &model.rows {
        if !days.contains(&row.day) {
            continue;
        }
        if !resource_ids.is_empty() && !resource_ids.contains(&row.resource_id) {
            continue;
        }
        total += row.overload;
    }
    LoadSummary {
        total: round2(total),
    }
}

fn has_unknown(model: &Model, resource_ids: &[String]) -> bool {
    model.rows.iter().any(|row| {
        row.unknown
            && (resource_ids.is_empty() || resource_ids.contains(&row.resource_id))
    })
}

pub fn preview_move(
    tasks: &[Task],
    resources: &[Resource],
    assignments: &[Assignment],
    options: &Options,
    request: &MoveRequest,
) -> Option<Preview> {
    let calendar = create_calendar(options);
    let mut moved_id = request.task_id.clone().unwrap_or_default();
    if moved_id.is_empty() {
        if let Some(assignment_id) = &request.assignment_id {
            if let Some(found) = assignments
                .iter()
                .find(|assignment| &assignment.id == assignment_id)
            {
                moved_id = found.task_id.clone();
            }
        }
    }
    let moved_task = tasks.iter().find(|task| task.id == moved_id)?.clone();
    let original_start = parse_day(&moved_task.start_date)?;
    let requested_day = match &request.to_date {
        Some(value) => parse_day(value)?,
        None => {
            let shift = request.shift_days?;
            calendar.shift(original_start, shift)
        }
    };
    let target_day = calendar.snap(requested_day);
    let duration = duration_of(&moved_task);
    let delta = working_delta(&calendar, original_start, target_day);
    let origin_source = match &options.project_start {
        Some(value) => parse_day(value),
        None => None,
    };
    let before = schedule(tasks, &calendar, origin_source);

    let mut candidate_tasks = tasks.to_vec();
    for task in &mut candidate_tasks {
        if task.id == moved_id {
            task.start_date = date_from_day(target_day);
            task.end_date = Some(date_from_day(calendar.shift(target_day, duration - 1)));
        }
    }
    let candidate_assignments: Vec<Assignment> = assignments
        .iter()
        .map(|assignment| {
            if assignment.task_id == moved_id {
                shift_assignment(assignment, &calendar, delta)
            } else {
                assignment.clone()
            }
        })
        .collect();
    let after = schedule(&candidate_tasks, &calendar, origin_source);

    let mut resource_ids: Vec<String> = Vec::new();
    for assignment in assignments.iter().chain(candidate_assignments.iter()) {
        if assignment.task_id != moved_id || assignment.resource_id.is_empty() {
            continue;
        }
        if !resource_ids.contains(&assignment.resource_id) {
            resource_ids.push(assignment.resource_id.clone());
        }
    }

    let before_model = simulate(tasks, resources, assignments, options);
    let after_model = simulate(&candidate_tasks, resources, &candidate_assignments, options);

    let mut focus: Vec<i64> = Vec::new();
    for model in [&before_model, &after_model] {
        for allocation in &model.allocations {
            if allocation.task_id != moved_id {
                continue;
            }
            for day in &allocation.days {
                if !focus.contains(day) {
                    focus.push(*day);
                }
            }
        }
    }
    focus.sort_unstable();

    let mut violations = Vec::new();
    for dep in &moved_task.dependencies {
        if dep.predecessor_id.is_empty() {
            continue;
        }
        let pred = match after.tasks.get(&dep.predecessor_id) {
            Some(row) => row,
            None => continue,
        };
        let kind = normalize_type(&dep.dependency_type);
        let lag = dep.lag_days;
        let needed = match kind.as_str() {
            "start_to_start" => calendar.shift(pred.early_start, lag),
            "finish_to_finish" => {
                calendar.shift(calendar.shift(pred.early_finish, lag), -(duration - 1))
            }
            "start_to_finish" => {
                calendar.shift(calendar.shift(pred.early_start, lag), -(duration - 1))
            }
            _ => calendar.shift(pred.early_finish, 1 + lag),
        };
        if needed > target_day {
            let pred_name = match tasks.iter().find(|task| task.id == dep.predecessor_id) {
                Some(task) => task_name(task),
                None => dep.predecessor_id.clone(),
            };
            violations.push(Violation {
                task_id: moved_id.clone(),
                task_name: task_name(&moved_task),
                predecessor_id: dep.predecessor_id.clone(),
                predecessor_name: pred_name,
                requested: date_from_day(target_day),
                required: date_from_day(needed),
                kind,
                lag,
            });
        }
    }

    let mut ids: Vec<String> = Vec::new();
    for id in before.order.iter().chain(after.order.iter()) {
        if !ids.contains(id) {
            ids.push(id.clone());
        }
    }
    let mut impacted = Vec::new();
    for id in ids {
        let before_row = before.tasks.get(&id);
        let after_row = after.tasks.get(&id);
        let changed = match (before_row, after_row) {
            (Some(a), Some(b)) => {
                a.early_start != b.early_start
                    || a.early_finish != b.early_finish
                    || a.total_float != b.total_float
                    || a.free_float != b.free_float
                    || a.is_critical != b.is_critical
            }
            _ => true,
        };
        if !changed && id != moved_id {
            continue;
        }
        let name = match tasks.iter().find(|task| task.id == id) {
            Some(task) => task_name(task),
            None => id.clone(),
        };
        let before_desc = match describe(before_row) {
            Some(value) => value,
            None => continue,
        };
        let after_desc = match describe(after_row) {
            Some(value) => value,
            None => continue,
        };
        impacted.push(TaskDiff {
            id,
            name,
            before: before_desc,
            after: after_desc,
        });
    }

    let milestone_id = request.milestone_id.as_deref();
    let before_milestone = milestone_for(&before, tasks, milestone_id);
    let after_milestone = milestone_for(&after, &candidate_tasks, milestone_id);
    let delayed = after_milestone.date > before_milestone.date;
    let advanced = after_milestone.date < before_milestone.date;

    let critical_before: Vec<String> = before
        .order
        .iter()
        .filter(|id| before.tasks.get(*id).map(|row| row.is_critical) == Some(true))
        .cloned()
        .collect();
    let critical_after: Vec<String> = after
        .order
        .iter()
        .filter(|id| after.tasks.get(*id).map(|row| row.is_critical) == Some(true))
        .cloned()
        .collect();

    let load_before = load_on(&before_model, &focus, &resource_ids);
    let load_after = load_on(&after_model, &focus, &resource_ids);

    let status = if before.has_cycle || after.has_cycle {
        "cycle"
    } else if !violations.is_empty() {
        "blocked"
    } else if has_unknown(&before_model, &resource_ids) || has_unknown(&after_model, &resource_ids) {
        "unknown"
    } else if load_after.total > 0.0 {
        "overload"
    } else if delayed {
        "delay"
    } else {
        "feasible"
    };

    Some(Preview {
        revision: options.revision.clone(),
        status: status.to_string(),
        feasible: status == "feasible",
        move: MoveInfo {
            task_id: moved_id.clone(),
            task_name: task_name(&moved_task),
            from_date: date_from_day(original_start),
            to_date: date_from_day(target_day),
            requested_date: date_from_day(requested_day),
            snapped: target_day != requested_day,
            working_days: delta,
        },
        milestone: MilestoneDiff {
            before: before_milestone,
            after: after_milestone,
            delayed,
            advanced,
        },
        impacted_tasks: impacted,
        violated_dependencies: violations,
        critical_changed: critical_before.join("|") != critical_after.join("|"),
        load: PreviewLoad {
            before: load_before,
            after: load_after,
        },
    })
}

fn working_delta(calendar: &Calendar, from: i64, to: i64) -> i64 {
    if from == to {
        return 0;
    }
    if to > from {
        calendar.count_working_days(from, to)
    } else {
        -calendar.count_working_days(to, from)
    }
}

pub fn is_stale(preview: Option<&Preview>, revision: Option<&str>) -> bool {
    let preview = match preview {
        Some(value) => value,
        None => return true,
    };
    match (&preview.revision, revision) {
        (None, _) => false,
        (_, None) => false,
        (Some(a), Some(b)) => a != b,
    }
}
