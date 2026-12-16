use regex::Regex;
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
pub struct Dependency {
    pub predecessor_id: String,
    pub dependency_type: String,
    pub lag_days: i64,
}

#[derive(Clone, Debug, Default)]
pub struct Task {
    pub id: String,
    pub name: String,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub duration_days: Option<i64>,
    pub is_milestone: bool,
    pub task_type: Option<String>,
    pub dependencies: Vec<Dependency>,
}

pub fn day_number(date: &str) -> Option<i64> {
    let parts: Vec<&str> = date.split('-').collect();
    if parts.len() != 3 {
        return None;
    }
    let year: i64 = parts[0].parse().ok()?;
    let month: i64 = parts[1].parse().ok()?;
    let day: i64 = parts[2].parse().ok()?;
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146097 + doe - 719468)
}

pub fn date_from_day(days: i64) -> String {
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    format!("{year:04}-{m:02}-{d:02}")
}

pub fn inclusive_duration_days(start: &str, end: &str) -> i64 {
    match (day_number(start), day_number(end)) {
        (Some(start), Some(end)) if end >= start => end - start + 1,
        _ => 1,
    }
}

fn is_milestone(task: &Task) -> bool {
    task.is_milestone
        || task
            .task_type
            .as_deref()
            .map(|value| value.eq_ignore_ascii_case("milestone"))
            .unwrap_or(false)
}

pub fn task_duration_days(task: &Task) -> Option<i64> {
    if is_milestone(task) {
        return Some(1);
    }
    if let Some(value) = task.duration_days {
        if value > 0 {
            return Some(value.max(1));
        }
    }
    let start = task.start_date.as_deref().and_then(day_number);
    let end = task.end_date.as_deref().and_then(day_number);
    match (start, end) {
        (Some(start), Some(end)) if end >= start => Some(end - start + 1),
        _ => None,
    }
}

pub fn duration_of(task: &Task) -> i64 {
    let mut value = task.duration_days.map(|value| value as f64);
    if !value.map(|value| value > 0.0).unwrap_or(false) {
        let start = task.start_date.as_deref().and_then(day_number);
        let end = task.end_date.as_deref().and_then(day_number);
        value = Some(match (start, end) {
            (Some(start), Some(end)) if end >= start => (end - start + 1) as f64,
            _ => 1.0,
        });
    }
    if is_milestone(task) {
        value = Some(1.0);
    }
    let value = value.unwrap_or(1.0).round() as i64;
    value.max(1)
}

pub fn days_label(days: f64) -> String {
    if !days.is_finite() || days < 0.0 {
        "-".into()
    } else {
        format!("{}d", days.round() as i64)
    }
}

pub fn duration_label(task: &Task) -> String {
    match task_duration_days(task) {
        Some(days) => days_label(days as f64),
        None => "-".into(),
    }
}

pub fn create_task_payload(
    name: &str,
    start: &str,
    end: &str,
    project_id: &str,
) -> (String, Value) {
    let duration = inclusive_duration_days(start, if end.is_empty() { start } else { end });
    (
        format!("/api/projects/{project_id}/tasks"),
        json!({
            "name": name,
            "start_date": start,
            "duration_days": duration,
        }),
    )
}

#[derive(Clone, Debug)]
pub struct TaskAnalysis {
    pub late_start_date: String,
    pub late_finish_date: String,
    pub total_float_days: i64,
    pub free_float_days: i64,
    pub elapsed_span: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct ScheduleResult {
    pub tasks: BTreeMap<String, TaskAnalysis>,
    pub span_days: i64,
}

pub fn local_schedule(tasks: &[Task]) -> ScheduleResult {
    let mut early_start: BTreeMap<String, i64> = BTreeMap::new();
    let mut early_finish: BTreeMap<String, i64> = BTreeMap::new();
    let mut durations: BTreeMap<String, i64> = BTreeMap::new();
    for task in tasks {
        let duration = task_duration_days(task).unwrap_or(1);
        durations.insert(task.id.clone(), duration);
        let mut start = task
            .start_date
            .as_deref()
            .and_then(day_number)
            .unwrap_or(0);
        for dep in &task.dependencies {
            let pred_start = early_start.get(&dep.predecessor_id).copied().unwrap_or(start);
            let pred_finish = early_finish
                .get(&dep.predecessor_id)
                .copied()
                .unwrap_or(pred_start + durations.get(&dep.predecessor_id).copied().unwrap_or(1) - 1);
            let kind = dep.dependency_type.to_ascii_lowercase();
            let constraint = match kind.as_str() {
                "start_to_start" => pred_start + dep.lag_days,
                "finish_to_finish" => pred_finish + dep.lag_days - duration + 1,
                "start_to_finish" => pred_start + dep.lag_days - duration + 1,
                _ => pred_finish + dep.lag_days + 1,
            };
            if constraint > start {
                start = constraint;
            }
        }
        early_start.insert(task.id.clone(), start);
        early_finish.insert(task.id.clone(), start + duration - 1);
    }
    let project_start = early_start.values().copied().min().unwrap_or(0);
    let project_end = early_finish.values().copied().max().unwrap_or(project_start);
    let span_days = project_end - project_start + 1;
    let mut late_start: BTreeMap<String, i64> = BTreeMap::new();
    let mut late_finish: BTreeMap<String, i64> = BTreeMap::new();
    let mut results: BTreeMap<String, TaskAnalysis> = BTreeMap::new();
    for task in tasks.iter().rev() {
        let duration = durations.get(&task.id).copied().unwrap_or(1);
        let mut finish = project_end;
        let mut free = project_end - early_finish.get(&task.id).copied().unwrap_or(project_end);
        for successor in tasks {
            for dep in &successor.dependencies {
                if dep.predecessor_id != task.id {
                    continue;
                }
                let succ_late_start = late_start
                    .get(&successor.id)
                    .copied()
                    .unwrap_or(project_end);
                let succ_late_finish = late_finish
                    .get(&successor.id)
                    .copied()
                    .unwrap_or(project_end);
                let succ_early_start = early_start
                    .get(&successor.id)
                    .copied()
                    .unwrap_or(project_start);
                let kind = dep.dependency_type.to_ascii_lowercase();
                let (bound, free_bound) = match kind.as_str() {
                    "start_to_start" => (
                        succ_late_start - dep.lag_days + duration - 1,
                        succ_early_start - dep.lag_days - early_start[&task.id],
                    ),
                    "finish_to_finish" => (
                        succ_late_finish - dep.lag_days,
                        early_finish[&successor.id]
                            - dep.lag_days
                            - early_finish[&task.id],
                    ),
                    "start_to_finish" => (
                        succ_late_finish - dep.lag_days + duration - 1,
                        early_finish[&successor.id]
                            - dep.lag_days
                            + duration
                            - 1
                            - early_start[&task.id],
                    ),
                    _ => (
                        succ_late_start - dep.lag_days - 1,
                        succ_early_start - dep.lag_days - 1 - early_finish[&task.id],
                    ),
                };
                if bound < finish {
                    finish = bound;
                }
                if free_bound < free {
                    free = free_bound;
                }
            }
        }
        let start = finish - duration + 1;
        late_start.insert(task.id.clone(), start);
        late_finish.insert(task.id.clone(), finish);
        let total = start - early_start.get(&task.id).copied().unwrap_or(start);
        results.insert(
            task.id.clone(),
            TaskAnalysis {
                late_start_date: date_from_day(start),
                late_finish_date: date_from_day(finish),
                total_float_days: total.max(0),
                free_float_days: free.max(0),
                elapsed_span: Some(span_days as f64),
            },
        );
    }
    ScheduleResult {
        tasks: results,
        span_days,
    }
}

pub fn analysis_from_fixture(fixture: &Value, task_id: &str) -> Option<TaskAnalysis> {
    let rows = fixture.get("float_analysis")?.as_array()?;
    let row = rows
        .iter()
        .find(|row| row.get("task_id").and_then(|value| value.as_str()) == Some(task_id))?;
    Some(TaskAnalysis {
        late_start_date: row
            .get("late_start")
            .and_then(|value| value.as_str())
            .unwrap_or("-")
            .to_string(),
        late_finish_date: row
            .get("late_finish")
            .and_then(|value| value.as_str())
            .unwrap_or("-")
            .to_string(),
        total_float_days: row
            .get("total_float_days")
            .and_then(|value| value.as_i64())
            .unwrap_or(0),
        free_float_days: row
            .get("free_float_days")
            .and_then(|value| value.as_i64())
            .unwrap_or(0),
        elapsed_span: fixture
            .get("total_duration_days")
            .and_then(|value| value.as_f64()),
    })
}

pub fn analysis_markup(analysis: &TaskAnalysis) -> String {
    format!(
        "<div class=\"td-section td-analysis\"><h5>Schedule analysis</h5><div class=\"td-grid\">\
         <div><label>Late start</label><span>{}</span></div>\
         <div><label>Late finish</label><span>{}</span></div>\
         <div><label>Total float</label><span>{}</span></div>\
         <div><label>Free float</label><span>{}</span></div>\
         <div><label>Elapsed span</label><span>{}</span></div></div></div>",
        analysis.late_start_date,
        analysis.late_finish_date,
        days_label(analysis.total_float_days as f64),
        days_label(analysis.free_float_days as f64),
        days_label(analysis.elapsed_span.unwrap_or(-1.0))
    )
}

pub fn gantt_analysis_text(analysis: &TaskAnalysis, span_days: i64) -> String {
    let mut parts = Vec::new();
    if !analysis.late_start_date.is_empty() {
        parts.push(format!("Late start {}", analysis.late_start_date));
    }
    if !analysis.late_finish_date.is_empty() {
        parts.push(format!("Late finish {}", analysis.late_finish_date));
    }
    parts.push(format!("Total float {}", days_label(analysis.total_float_days as f64)));
    parts.push(format!("Free float {}", days_label(analysis.free_float_days as f64)));
    parts.push(format!("Elapsed span {}", days_label(span_days as f64)));
    format!(" · {}", parts.join(" · "))
}

pub fn gantt_title(task: &Task, analysis: &TaskAnalysis, span_days: i64) -> String {
    let duration = task_duration_days(task).unwrap_or(1);
    let critical = analysis.total_float_days == 0;
    format!(
        "{} (0% · {}){}{}",
        task.name,
        days_label(duration as f64),
        if critical { " — Critical" } else { "" },
        gantt_analysis_text(analysis, span_days)
    )
}

pub fn has_key_line(ftl: &str, key: &str) -> bool {
    Regex::new(&format!(r"(?m)^{} = .+$", regex::escape(key)))
        .map(|re| re.is_match(ftl))
        .unwrap_or(false)
}
