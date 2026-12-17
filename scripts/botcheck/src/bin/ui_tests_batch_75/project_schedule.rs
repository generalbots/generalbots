use crate::project_calendar::Calendar;
use crate::project_types::{Task};
use crate::support::{date_from_day, parse_day};
use std::collections::HashMap;

pub fn normalize_type(value: &str) -> String {
    let key = value.trim().to_lowercase().replace(' ', "_").replace('-', "_");
    match key.as_str() {
        "finish_to_start" | "fs" | "finishstart" => "finish_to_start".to_string(),
        "start_to_start" | "ss" | "startstart" => "start_to_start".to_string(),
        "finish_to_finish" | "ff" | "finishfinish" => "finish_to_finish".to_string(),
        "start_to_finish" | "sf" | "startfinish" => "start_to_finish".to_string(),
        _ => "finish_to_start".to_string(),
    }
}

pub fn duration_of(task: &Task) -> i64 {
    if task.duration_days.is_finite() && task.duration_days > 0.0 {
        let rounded = task.duration_days.round() as i64;
        return if rounded < 1 { 1 } else { rounded };
    }
    if task.is_milestone {
        return 0;
    }
    let start = parse_day(&task.start_date);
    let end = match &task.end_date {
        Some(text) => parse_day(text),
        None => None,
    };
    let value = match (start, end) {
        (Some(a), Some(b)) if b >= a => (b - a + 1) as f64,
        _ => 1.0,
    };
    let rounded = value.round() as i64;
    if rounded < 1 {
        1
    } else {
        rounded
    }
}

fn finish_offset(duration: i64) -> i64 {
    (duration - 1).max(0)
}

fn fs_start_offset(successor_duration: i64) -> i64 {
    if successor_duration > 0 { 1 } else { 0 }
}

#[derive(Clone, Debug)]
pub struct ScheduledTask {
    pub id: String,
    pub duration_days: i64,
    pub is_milestone: bool,
    pub early_start: i64,
    pub early_finish: i64,
    pub late_start: i64,
    pub late_finish: i64,
    pub total_float: i64,
    pub free_float: i64,
    pub is_critical: bool,
}

impl ScheduledTask {
    pub fn early_start_date(&self) -> String {
        date_from_day(self.early_start)
    }

    pub fn early_finish_date(&self) -> String {
        date_from_day(self.early_finish)
    }
}

#[derive(Clone, Debug)]
pub struct ScheduleResult {
    pub tasks: HashMap<String, ScheduledTask>,
    pub order: Vec<String>,
    pub project_start: i64,
    pub project_end: i64,
    pub has_cycle: bool,
}

#[derive(Clone)]
struct Edge {
    other: String,
    kind: String,
    lag: i64,
}

#[derive(Clone, Copy)]
struct Early {
    start: i64,
    finish: i64,
    duration: i64,
    milestone: bool,
}

#[derive(Clone, Copy)]
struct Late {
    start: i64,
    finish: i64,
}

pub fn task_name(task: &Task) -> String {
    if !task.name.is_empty() {
        task.name.clone()
    } else {
        task.id.clone()
    }
}

pub fn schedule(tasks: &[Task], calendar: &Calendar, origin_source: Option<i64>) -> ScheduleResult {
    let mut order = Vec::new();
    let mut by_id: HashMap<String, &Task> = HashMap::new();
    for task in tasks {
        if task.id.is_empty() || by_id.contains_key(&task.id) {
            continue;
        }
        by_id.insert(task.id.clone(), task);
        order.push(task.id.clone());
    }

    let mut min_stored: Option<i64> = None;
    for id in &order {
        if let Some(task) = by_id.get(id) {
            if let Some(stored) = parse_day(&task.start_date) {
                min_stored = Some(match min_stored {
                    Some(current) if current <= stored => current,
                    _ => stored,
                });
            }
        }
    }
    let origin_source = match origin_source.or(min_stored) {
        Some(day) => day,
        None => 0,
    };
    let origin = calendar.snap(origin_source);

    let mut in_degree: HashMap<String, i64> = HashMap::new();
    let mut incoming: HashMap<String, Vec<Edge>> = HashMap::new();
    let mut outgoing: HashMap<String, Vec<Edge>> = HashMap::new();
    for id in &order {
        in_degree.insert(id.clone(), 0);
        incoming.insert(id.clone(), Vec::new());
        outgoing.insert(id.clone(), Vec::new());
    }
    for succ_id in &order {
        if let Some(task) = by_id.get(succ_id) {
            for dep in &task.dependencies {
                if !by_id.contains_key(&dep.predecessor_id) {
                    continue;
                }
                if let Some(degree) = in_degree.get_mut(succ_id) {
                    *degree += 1;
                }
                let kind = normalize_type(&dep.dependency_type);
                if let Some(list) = incoming.get_mut(succ_id) {
                    list.push(Edge {
                        other: dep.predecessor_id.clone(),
                        kind: kind.clone(),
                        lag: dep.lag_days,
                    });
                }
                if let Some(list) = outgoing.get_mut(&dep.predecessor_id) {
                    list.push(Edge {
                        other: succ_id.clone(),
                        kind,
                        lag: dep.lag_days,
                    });
                }
            }
        }
    }

    let mut early: HashMap<String, Early> = HashMap::new();
    let mut queue: Vec<String> = order
        .iter()
        .filter(|id| in_degree.get(*id).copied() == Some(0))
        .cloned()
        .collect();
    let mut processed: Vec<String> = Vec::new();

    let initial_start = |task: &Task| -> i64 {
        match parse_day(&task.start_date) {
            Some(stored) => origin.max(calendar.snap(stored)),
            None => origin,
        }
    };

    while !queue.is_empty() {
        let id = queue.remove(0);
        if !early.contains_key(&id) {
            if let Some(task) = by_id.get(&id) {
                let duration = duration_of(task);
                let start = initial_start(task);
                early.insert(
                    id.clone(),
                    Early {
                        start,
                        finish: calendar.shift(start, finish_offset(duration)),
                        duration,
                        milestone: task.is_milestone,
                    },
                );
            }
        }
        processed.push(id.clone());
        let edges = match outgoing.get(&id) {
            Some(list) => list.clone(),
            None => Vec::new(),
        };
        for edge in edges {
            let pred = match early.get(&id) {
                Some(value) => *value,
                None => continue,
            };
            let succ_task = match by_id.get(&edge.other) {
                Some(task) => *task,
                None => continue,
            };
            let succ_duration = duration_of(succ_task);
            let need_start = match edge.kind.as_str() {
                "start_to_start" => calendar.shift(pred.start, edge.lag),
                "finish_to_finish" => {
                    calendar.shift(calendar.shift(pred.finish, edge.lag), -finish_offset(succ_duration))
                }
                "start_to_finish" => {
                    calendar.shift(calendar.shift(pred.start, edge.lag), -finish_offset(succ_duration))
                }
                _ => calendar.shift(pred.finish, fs_start_offset(succ_duration) + edge.lag),
            };
            let stored_start = initial_start(succ_task);
            let succ_start = calendar.snap(stored_start.max(need_start));
            let succ_finish = calendar.shift(succ_start, finish_offset(succ_duration));
            let replace = match early.get(&edge.other) {
                None => true,
                Some(existing) => {
                    succ_start > existing.start
                        || (succ_start == existing.start && succ_finish > existing.finish)
                }
            };
            if replace {
                early.insert(
                    edge.other.clone(),
                    Early {
                        start: succ_start,
                        finish: succ_finish,
                        duration: succ_duration,
                        milestone: succ_task.is_milestone,
                    },
                );
            }
            if let Some(degree) = in_degree.get_mut(&edge.other) {
                *degree -= 1;
                if *degree == 0 {
                    queue.push(edge.other.clone());
                }
            }
        }
    }

    let has_cycle = processed.len() != order.len();
    let cycle_ids: Vec<String> = order
        .iter()
        .filter(|id| !processed.contains(id))
        .cloned()
        .collect();
    for id in &cycle_ids {
        if let Some(task) = by_id.get(id) {
            let duration = duration_of(task);
            let start = initial_start(task);
            early.insert(
                id.clone(),
                Early {
                    start,
                    finish: calendar.shift(start, finish_offset(duration)),
                    duration,
                    milestone: task.is_milestone,
                },
            );
        }
    }

    let mut project_start: Option<i64> = None;
    let mut project_end: Option<i64> = None;
    for id in &order {
        if let Some(row) = early.get(id) {
            project_start = Some(match project_start {
                Some(current) if current <= row.start => current,
                _ => row.start,
            });
            project_end = Some(match project_end {
                Some(current) if current >= row.finish => current,
                _ => row.finish,
            });
        }
    }
    let project_start = project_start.unwrap_or(origin);
    let project_end = project_end.unwrap_or(project_start);

    let mut late: HashMap<String, Late> = HashMap::new();
    for id in &order {
        if let Some(task) = by_id.get(id) {
            let duration = duration_of(task);
            late.insert(
                id.clone(),
                Late {
                    start: calendar.shift(project_end, -finish_offset(duration)),
                    finish: project_end,
                },
            );
        }
    }

    for succ_id in processed.iter().rev() {
        let succ_late = match late.get(succ_id) {
            Some(value) => *value,
            None => continue,
        };
        let edges = match incoming.get(succ_id) {
            Some(list) => list.clone(),
            None => Vec::new(),
        };
        let succ_duration = duration_of(&by_id[succ_id]);
        for edge in edges {
            let pred_task = match by_id.get(&edge.other) {
                Some(task) => *task,
                None => continue,
            };
            let pred_duration = duration_of(pred_task);
            let bound_finish = match edge.kind.as_str() {
                "start_to_start" => calendar.shift(
                    calendar.shift(succ_late.start, -edge.lag),
                    finish_offset(pred_duration),
                ),
                "finish_to_finish" => calendar.shift(succ_late.finish, -edge.lag),
                "start_to_finish" => calendar.shift(
                    calendar.shift(succ_late.finish, -edge.lag),
                    finish_offset(pred_duration),
                ),
                _ => calendar.shift(
                    succ_late.start,
                    -(fs_start_offset(succ_duration) + edge.lag),
                ),
            };
            if let Some(pred_late) = late.get_mut(&edge.other) {
                if bound_finish < pred_late.finish {
                    pred_late.finish = bound_finish;
                    pred_late.start = calendar.shift(bound_finish, -finish_offset(pred_duration));
                } else {
                    let candidate = calendar.shift(bound_finish, -finish_offset(pred_duration));
                    if candidate < pred_late.start {
                        pred_late.start = candidate;
                    }
                }
            }
        }
    }

    let mut result = HashMap::new();
    for id in &order {
        let task = match by_id.get(id) {
            Some(value) => *value,
            None => continue,
        };
        let e = match early.get(id) {
            Some(value) => *value,
            None => continue,
        };
        let l = match late.get(id) {
            Some(value) => *value,
            None => continue,
        };
        let total_float = calendar.count_working_days(e.start, l.start).max(0);
        let mut free_float = total_float;
        if let Some(edges) = outgoing.get(id) {
            if !edges.is_empty() {
                let mut best: Option<i64> = None;
                for edge in edges {
                    let succ = match early.get(&edge.other) {
                        Some(value) => *value,
                        None => continue,
                    };
                    let allowed_finish = match edge.kind.as_str() {
                        "start_to_start" => calendar.shift(
                            calendar.shift(succ.start, -edge.lag),
                            finish_offset(e.duration),
                        ),
                        "finish_to_finish" => calendar.shift(succ.finish, -edge.lag),
                        "start_to_finish" => calendar.shift(
                            calendar.shift(succ.finish, -edge.lag),
                            finish_offset(e.duration),
                        ),
                        _ => calendar.shift(
                            succ.start,
                            -(fs_start_offset(succ.duration) + edge.lag),
                        ),
                    };
                    let gap = calendar.count_working_days(e.finish + 1, allowed_finish + 1);
                    best = Some(match best {
                        Some(current) if current <= gap => current,
                        _ => gap,
                    });
                }
                if let Some(value) = best {
                    free_float = value;
                }
            }
        }
        result.insert(
            id.clone(),
            ScheduledTask {
                id: task.id.clone(),
                duration_days: e.duration,
                is_milestone: e.milestone,
                early_start: e.start,
                early_finish: e.finish,
                late_start: l.start,
                late_finish: l.finish,
                total_float,
                free_float,
                is_critical: !cycle_ids.contains(id) && total_float == 0,
            },
        );
    }

    ScheduleResult {
        tasks: result,
        order,
        project_start,
        project_end,
        has_cycle,
    }
}
