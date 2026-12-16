use crate::project_calendar::{weekday_of, Calendar};
use crate::project_schedule::task_name;
use crate::project_types::{
    Allocation, Assignment, Contributor, LoadRow, Model, Options, Resource, Sums, Task, TaskRow,
};
use crate::support::{date_from_day, parse_day, round2};
use std::collections::{BTreeSet, HashMap, HashSet};

pub fn create_calendar(options: &Options) -> Calendar {
    Calendar::new(
        options.working_days.as_deref(),
        &options.holidays,
    )
}

fn hours_per_day(options: &Options) -> f64 {
    match options.hours_per_day {
        Some(value) if value > 0.0 => value,
        _ => 8.0,
    }
}

fn resource_units(resource: &Resource) -> f64 {
    resource.max_units.max(0.0) / 100.0
}

fn resource_hours(resource: &Resource, fallback: f64) -> f64 {
    match resource.hours_per_day {
        Some(value) if value > 0.0 => value,
        _ => fallback,
    }
}

fn unavailable_days(resource: &Resource) -> HashSet<i64> {
    let mut out = HashSet::new();
    for entry in &resource.unavailable {
        if let Some(day) = parse_day(entry) {
            out.insert(day);
        }
    }
    out
}

pub fn day_capacity(
    calendar: &Calendar,
    resource: &Resource,
    day: i64,
    unavailable: &HashSet<i64>,
    hpd: f64,
) -> f64 {
    if unavailable.contains(&day) {
        return 0.0;
    }
    if !calendar.is_working(day) {
        return 0.0;
    }
    round2(resource_hours(resource, hpd) * resource_units(resource))
}

fn day_reason(calendar: &Calendar, day: i64, unavailable: &HashSet<i64>) -> String {
    if unavailable.contains(&day) {
        return "time-off".to_string();
    }
    if calendar.is_working(day) {
        return "working".to_string();
    }
    if !calendar.working_days.contains(&weekday_of(day)) {
        "weekend".to_string()
    } else {
        "holiday".to_string()
    }
}

fn working_span(calendar: &Calendar, start: i64, end: i64) -> Vec<i64> {
    let mut days = Vec::new();
    let mut end_day = end;
    if end_day < start {
        end_day = start;
    }
    let mut cursor = start;
    let mut guard = 0;
    while cursor <= end_day && guard < 3660 {
        if calendar.is_working(cursor) {
            days.push(cursor);
        }
        cursor += 1;
        guard += 1;
    }
    if days.is_empty() {
        days.push(start);
    }
    days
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

fn build_allocations(
    assignments: &[Assignment],
    resources: &[Resource],
    calendar: &Calendar,
    hpd: f64,
) -> Vec<Allocation> {
    let mut by_id: HashMap<String, &Resource> = HashMap::new();
    for resource in resources {
        if !resource.id.is_empty() {
            by_id.insert(resource.id.clone(), resource);
        }
    }
    let mut out = Vec::new();
    for (index, assignment) in assignments.iter().enumerate() {
        if assignment.resource_id.is_empty() || assignment.task_id.is_empty() {
            continue;
        }
        let start = match parse_day(&assignment.start_date) {
            Some(day) => day,
            None => continue,
        };
        let end = parse_day(&assignment.end_date).unwrap_or(start);
        let empty_resource = Resource {
            id: String::new(),
            name: String::new(),
            max_units: 100.0,
            hours_per_day: None,
            unavailable: Vec::new(),
        };
        let resource = match by_id.get(&assignment.resource_id) {
            Some(found) => *found,
            None => &empty_resource,
        };
        let days = working_span(calendar, start, end);
        let known_work = assignment.work_hours.is_finite() && assignment.work_hours > 0.0;
        let known_units = assignment.units.is_finite() && assignment.units > 0.0;
        let per_day = if known_work {
            assignment.work_hours / days.len().max(1) as f64
        } else if known_units {
            (assignment.units / 100.0) * resource_hours(resource, hpd)
        } else {
            0.0
        };
        let id = if assignment.id.is_empty() {
            format!("assignment-{index}")
        } else {
            assignment.id.clone()
        };
        out.push(Allocation {
            id,
            task_id: assignment.task_id.clone(),
            resource_id: assignment.resource_id.clone(),
            start,
            end,
            days,
            per_day,
            unknown: !known_work && !known_units,
        });
    }
    out
}

type Buckets = HashMap<(String, i64), HashMap<String, BucketEntry>>;

fn bucket_allocations(allocations: &[Allocation]) -> Buckets {
    let mut buckets: Buckets = HashMap::new();
    for allocation in allocations {
        for day in &allocation.days {
            let key = (allocation.resource_id.clone(), *day);
            let entry_map = buckets.entry(key).or_default();
            match entry_map.get_mut(&allocation.task_id) {
                None => {
                    entry_map.insert(
                        allocation.task_id.clone(),
                        BucketEntry {
                            hours: allocation.per_day,
                            unknown: allocation.unknown,
                            assignments: vec![allocation.id.clone()],
                        },
                    );
                }
                Some(entry) => {
                    if allocation.per_day > entry.hours {
                        entry.hours = allocation.per_day;
                    }
                    entry.unknown = entry.unknown || allocation.unknown;
                    if !entry.assignments.contains(&allocation.id) {
                        entry.assignments.push(allocation.id.clone());
                    }
                }
            }
        }
    }
    buckets
}

pub fn simulate(
    tasks: &[Task],
    resources: &[Resource],
    assignments: &[Assignment],
    options: &Options,
) -> Model {
    let calendar = create_calendar(options);
    let hpd = hours_per_day(options);
    let mut names: HashMap<String, String> = HashMap::new();
    for task in tasks {
        if !task.id.is_empty() {
            names.insert(task.id.clone(), task_name(task));
        }
    }
    let mut resource_by_id: HashMap<String, &Resource> = HashMap::new();
    for resource in resources {
        if !resource.id.is_empty() {
            resource_by_id.insert(resource.id.clone(), resource);
        }
    }
    let allocations = build_allocations(assignments, resources, &calendar, hpd);
    let buckets = bucket_allocations(&allocations);

    let mut ordered_ids: Vec<String> = Vec::new();
    for resource in resources {
        if !resource.id.is_empty() && !ordered_ids.contains(&resource.id) {
            ordered_ids.push(resource.id.clone());
        }
    }
    for allocation in &allocations {
        if !ordered_ids.contains(&allocation.resource_id) {
            ordered_ids.push(allocation.resource_id.clone());
        }
    }

    let mut rows = Vec::new();
    let mut unknown_tasks: BTreeSet<String> = BTreeSet::new();
    let mut total_capacity = 0.0;
    let mut total_allocated = 0.0;
    let mut total_overload = 0.0;

    for resource_id in &ordered_ids {
        let owned_resource = Resource {
            id: resource_id.clone(),
            name: resource_id.clone(),
            max_units: 100.0,
            hours_per_day: None,
            unavailable: Vec::new(),
        };
        let resource = match resource_by_id.get(resource_id) {
            Some(found) => *found,
            None => &owned_resource,
        };
        let unavailable = unavailable_days(resource);
        let mine: Vec<&Allocation> = allocations
            .iter()
            .filter(|allocation| &allocation.resource_id == resource_id)
            .collect();
        if mine.is_empty() {
            continue;
        }
        let mut start: Option<i64> = None;
        let mut end: Option<i64> = None;
        for allocation in &mine {
            for day in &allocation.days {
                start = Some(match start {
                    Some(current) if current <= *day => current,
                    _ => *day,
                });
                end = Some(match end {
                    Some(current) if current >= *day => current,
                    _ => *day,
                });
            }
        }
        let (mut cursor, end_day) = match (start, end) {
            (Some(a), Some(b)) => (a, b),
            _ => continue,
        };
        let mut guard = 0;
        while cursor <= end_day && guard < 3660 {
            let capacity = day_capacity(&calendar, resource, cursor, &unavailable, hpd);
            let reason = day_reason(&calendar, cursor, &unavailable);
            let mut task_rows = Vec::new();
            let mut allocated = 0.0;
            let mut unknown_row = false;
            let key = (resource_id.clone(), cursor);
            if let Some(bucket) = buckets.get(&key) {
                for (task_id, entry) in bucket {
                    task_rows.push(TaskRow {
                        id: task_id.clone(),
                        name: names.get(task_id).cloned().unwrap_or_else(|| task_id.clone()),
                        hours: round2(entry.hours),
                        unknown: entry.unknown,
                        assignments: entry.assignments.clone(),
                    });
                    allocated += entry.hours;
                    if entry.unknown {
                        unknown_row = true;
                        unknown_tasks.insert(task_id.clone());
                    }
                }
            }
            allocated = round2(allocated);
            if capacity > 0.0 || allocated > 0.0 || unknown_row {
                let overload = round2((allocated - capacity).max(0.0));
                let remaining = round2((capacity - allocated).max(0.0));
                task_rows.sort_by(|a, b| {
                    b.hours
                        .partial_cmp(&a.hours)
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
                rows.push(LoadRow {
                    resource_id: resource_id.clone(),
                    resource_name: if resource.name.is_empty() {
                        resource_id.clone()
                    } else {
                        resource.name.clone()
                    },
                    day: cursor,
                    date: date_from_day(cursor),
                    capacity,
                    allocated,
                    overload,
                    remaining,
                    reason,
                    unknown: unknown_row,
                    tasks: task_rows,
                });
                total_capacity += capacity;
                total_allocated += allocated;
                total_overload += overload;
            }
            cursor += 1;
            guard += 1;
        }
    }

    let overload_days = rows.iter().filter(|row| row.overload > 0.0).count();
    Model {
        revision: options.revision.clone(),
        hours_per_day: hpd,
        rows,
        allocations,
        sums: Sums {
            capacity: round2(total_capacity),
            allocated: round2(total_allocated),
            overload: round2(total_overload),
        },
        overload_days,
        unknown_tasks: unknown_tasks.into_iter().collect(),
    }
}

pub fn contributors(model: &Model) -> Vec<Contributor> {
    let mut list = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for row in &model.rows {
        if row.overload <= 0.0 {
            continue;
        }
        for task in &row.tasks {
            if task.hours <= 0.0 {
                continue;
            }
            let key = format!("{}|{}|{}", row.resource_id, task.id, row.day);
            if !seen.insert(key) {
                continue;
            }
            list.push(Contributor {
                task_id: task.id.clone(),
                task_name: task.name.clone(),
                resource_id: row.resource_id.clone(),
                resource_name: row.resource_name.clone(),
                day: row.day,
                date: row.date.clone(),
                hours: task.hours,
                overload: row.overload,
                unknown: task.unknown,
            });
        }
    }
    list
}

