use super::issue_3745_schedule::{date_from_day, day_number, Calendar, Task};
use std::collections::{BTreeMap, VecDeque};

#[derive(Clone, Debug)]
pub struct TaskResult {
    pub early_start_date: String,
    pub early_finish_date: String,
    pub total_float_days: i64,
    pub is_critical: bool,
}

#[derive(Clone, Debug)]
pub struct ScheduleResult {
    pub tasks: BTreeMap<String, TaskResult>,
    pub span_days: i64,
    pub working_days: i64,
    pub has_cycle: bool,
    pub cycle_ids: Vec<String>,
}

#[derive(Clone, Debug)]
struct Early {
    early_start: i64,
    early_finish: i64,
}

#[derive(Clone, Debug)]
struct Late {
    late_start: i64,
    late_finish: i64,
}

#[derive(Clone, Debug)]
struct Edge {
    other_id: String,
    typ: String,
    lag: i32,
}

fn task_start_day(task: &Task) -> Option<i64> {
    day_number(&task.start_date)
}

fn task_end_day(task: &Task) -> Option<i64> {
    if let Some(end) = day_number(&task.end_date) {
        return Some(end);
    }
    let start = task_start_day(task)?;
    if task.duration_days > 0 {
        Some(start + task.duration_days as i64 - 1)
    } else {
        None
    }
}

fn finish_offset(duration: i32) -> i32 {
    (duration - 1).max(0)
}

fn fs_start_offset(successor_duration: i32) -> i32 {
    if successor_duration > 0 { 1 } else { 0 }
}

fn duration_of(task: &Task) -> i32 {
    if task.duration_days > 0 {
        return task.duration_days;
    }
    if task.is_milestone {
        return 0;
    }
    match (task_start_day(task), task_end_day(task)) {
        (Some(start), Some(end)) if end >= start => (end - start + 1) as i32,
        _ => 1,
    }
}

pub fn schedule(
    tasks: &[Task],
    calendar: &Calendar,
    project_start: Option<&str>,
) -> ScheduleResult {
    let mut order = Vec::new();
    let mut by_id: BTreeMap<String, Task> = BTreeMap::new();
    for task in tasks {
        if task.id.is_empty() || by_id.contains_key(&task.id) {
            continue;
        }
        by_id.insert(task.id.clone(), task.clone());
        order.push(task.id.clone());
    }
    let mut min_stored: Option<i64> = None;
    for id in &order {
        if let Some(day) = task_start_day(&by_id[id]) {
            min_stored = Some(match min_stored {
                Some(existing) => existing.min(day),
                None => day,
            });
        }
    }
    let explicit = project_start.and_then(day_number);
    let origin_source = explicit.or(min_stored).unwrap_or(0);
    let origin = calendar.snap(origin_source);

    let mut in_degree: BTreeMap<String, usize> = BTreeMap::new();
    let mut incoming: BTreeMap<String, Vec<Edge>> = BTreeMap::new();
    let mut outgoing: BTreeMap<String, Vec<Edge>> = BTreeMap::new();
    for id in &order {
        in_degree.insert(id.clone(), 0);
        incoming.insert(id.clone(), Vec::new());
        outgoing.insert(id.clone(), Vec::new());
    }
    for succ_id in &order {
        let deps = by_id[succ_id].dependencies.clone();
        for dep in deps {
            if !by_id.contains_key(&dep.predecessor_id) {
                continue;
            }
            let typ = normalize_type_dep(&dep.dependency_type);
            if let Some(degree) = in_degree.get_mut(succ_id) {
                *degree += 1;
            }
            if let Some(list) = incoming.get_mut(succ_id) {
                list.push(Edge {
                    other_id: dep.predecessor_id.clone(),
                    typ: typ.clone(),
                    lag: dep.lag_days,
                });
            }
            if let Some(list) = outgoing.get_mut(&dep.predecessor_id) {
                list.push(Edge {
                    other_id: succ_id.clone(),
                    typ,
                    lag: dep.lag_days,
                });
            }
        }
    }

    let initial_start = |task: &Task| -> i64 {
        match task_start_day(task) {
            Some(stored) => origin.max(calendar.snap(stored)),
            None => origin,
        }
    };

    let mut early: BTreeMap<String, Early> = BTreeMap::new();
    let mut queue: VecDeque<String> = order
        .iter()
        .filter(|id| in_degree.get(*id).copied().unwrap_or(0) == 0)
        .cloned()
        .collect();
    let mut processed: Vec<String> = Vec::new();
    while let Some(id) = queue.pop_front() {
        if !early.contains_key(&id) {
            let task = &by_id[&id];
            let duration = duration_of(task);
            let start = initial_start(task);
            let finish = calendar.shift(start, finish_offset(duration));
            early.insert(
                id.clone(),
                Early {
                    early_start: start,
                    early_finish: finish,
                },
            );
        }
        processed.push(id.clone());
        for edge in outgoing[&id].clone() {
            let pred = early[&id].clone();
            let succ_task = &by_id[&edge.other_id];
            let succ_duration = duration_of(succ_task);
            let need_start = match edge.typ.as_str() {
                "start_to_start" => calendar.shift(pred.early_start, edge.lag),
                "finish_to_finish" => calendar.shift(
                    calendar.shift(pred.early_finish, edge.lag),
                    -finish_offset(succ_duration),
                ),
                "start_to_finish" => calendar.shift(
                    calendar.shift(pred.early_start, edge.lag),
                    -finish_offset(succ_duration),
                ),
                _ => calendar.shift(
                    pred.early_finish,
                    fs_start_offset(succ_duration) + edge.lag,
                ),
            };
            let mut succ_start = initial_start(succ_task);
            succ_start = calendar.snap(succ_start.max(need_start));
            let succ_finish = calendar.shift(succ_start, finish_offset(succ_duration));
            let replace = match early.get(&edge.other_id) {
                None => true,
                Some(current) => {
                    succ_start > current.early_start
                        || (succ_start == current.early_start
                            && succ_finish > current.early_finish)
                }
            };
            if replace {
                early.insert(
                    edge.other_id.clone(),
                    Early {
                        early_start: succ_start,
                        early_finish: succ_finish,
                    },
                );
            }
            if let Some(degree) = in_degree.get_mut(&edge.other_id) {
                *degree -= 1;
                if *degree == 0 {
                    queue.push_back(edge.other_id.clone());
                }
            }
        }
    }

    let has_cycle = processed.len() != order.len();
    let cycle_ids: Vec<String> = order
        .iter()
        .filter(|id| !processed.contains(*id))
        .cloned()
        .collect();
    for id in &cycle_ids {
        let task = &by_id[id];
        let duration = duration_of(task);
        let start = initial_start(task);
        early.insert(
            id.clone(),
            Early {
                early_start: start,
                early_finish: calendar.shift(start, finish_offset(duration)),
            },
        );
    }

    let mut project_start_day = i64::MAX;
    let mut project_end_day = i64::MIN;
    for id in &order {
        if let Some(value) = early.get(id) {
            project_start_day = project_start_day.min(value.early_start);
            project_end_day = project_end_day.max(value.early_finish);
        }
    }
    if project_start_day == i64::MAX {
        project_start_day = origin;
    }
    if project_end_day == i64::MIN {
        project_end_day = project_start_day;
    }

    let mut late: BTreeMap<String, Late> = BTreeMap::new();
    for id in &order {
        let duration = duration_of(&by_id[id]);
        late.insert(
            id.clone(),
            Late {
                late_finish: project_end_day,
                late_start: calendar.shift(project_end_day, -finish_offset(duration)),
            },
        );
    }
    for succ_id in processed.iter().rev() {
        let succ_late = match late.get(succ_id) {
            Some(value) => value.clone(),
            None => continue,
        };
        for edge in incoming[succ_id].clone() {
            let pred_duration = duration_of(&by_id[&edge.other_id]);
            let succ_duration = duration_of(&by_id[succ_id]);
            let bound_finish = match edge.typ.as_str() {
                "start_to_start" => calendar.shift(
                    calendar.shift(succ_late.late_start, -edge.lag),
                    finish_offset(pred_duration),
                ),
                "finish_to_finish" => calendar.shift(succ_late.late_finish, -edge.lag),
                "start_to_finish" => calendar.shift(
                    calendar.shift(succ_late.late_finish, -edge.lag),
                    finish_offset(pred_duration),
                ),
                _ => calendar.shift(
                    succ_late.late_start,
                    -(fs_start_offset(succ_duration) + edge.lag),
                ),
            };
            if let Some(pred_late) = late.get_mut(&edge.other_id) {
                if bound_finish < pred_late.late_finish {
                    pred_late.late_finish = bound_finish;
                    pred_late.late_start =
                        calendar.shift(bound_finish, -finish_offset(pred_duration));
                } else {
                    let candidate_start =
                        calendar.shift(bound_finish, -finish_offset(pred_duration));
                    if candidate_start < pred_late.late_start {
                        pred_late.late_start = candidate_start;
                    }
                }
            }
        }
    }

    let mut result_tasks = BTreeMap::new();
    for id in &order {
        let e = &early[id];
        let l = &late[id];
        let total_float = i64::max(
            0,
            calendar.count_working_days(e.early_start, l.late_start),
        );
        let is_critical = !cycle_ids.contains(id) && total_float == 0;
        result_tasks.insert(
            id.clone(),
            TaskResult {
                early_start_date: date_from_day(e.early_start),
                early_finish_date: date_from_day(e.early_finish),
                total_float_days: total_float,
                is_critical,
            },
        );
    }
    ScheduleResult {
        tasks: result_tasks,
        span_days: project_end_day - project_start_day + 1,
        working_days: calendar.count_working_days(project_start_day, project_end_day + 1),
        has_cycle,
        cycle_ids,
    }
}

fn normalize_type_dep(value: &str) -> String {
    super::issue_3745_schedule::normalize_type(value)
}
