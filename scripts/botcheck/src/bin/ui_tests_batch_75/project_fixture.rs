use crate::project_preview::preview_move;
use crate::project_types::{
    Assignment, Dependency, LoadRow, Model, MoveRequest, Options, Preview, Resource, Task,
};
use crate::support::{parse_day, read};
use serde_json::Value;

pub const MONDAY: &str = "2026-01-05";
pub const TUESDAY: &str = "2026-01-06";
pub const NEXT_MONDAY: &str = "2026-01-12";

fn text(value: &Value, key: &str) -> String {
    match value.get(key) {
        Some(Value::String(found)) => found.clone(),
        _ => String::new(),
    }
}

fn number(value: &Value, key: &str, fallback: f64) -> f64 {
    match value.get(key) {
        Some(Value::Number(found)) => match found.as_f64() {
            Some(parsed) => parsed,
            None => fallback,
        },
        _ => fallback,
    }
}

fn boolean(value: &Value, key: &str) -> bool {
    match value.get(key) {
        Some(Value::Bool(found)) => *found,
        _ => false,
    }
}

fn parse_tasks(value: &Value) -> Vec<Task> {
    let mut out = Vec::new();
    let list = match value.get("tasks").and_then(Value::as_array) {
        Some(found) => found,
        None => return out,
    };
    for item in list {
        let mut deps = Vec::new();
        if let Some(rows) = item.get("dependencies").and_then(Value::as_array) {
            for row in rows {
                deps.push(Dependency {
                    predecessor_id: text(row, "predecessor_id"),
                    dependency_type: text(row, "dependency_type"),
                    lag_days: number(row, "lag_days", 0.0) as i64,
                });
            }
        }
        out.push(Task {
            id: text(item, "id"),
            name: text(item, "name"),
            start_date: text(item, "start_date"),
            end_date: None,
            duration_days: number(item, "duration_days", 1.0),
            is_milestone: boolean(item, "is_milestone"),
            dependencies: deps,
        });
    }
    out
}

fn parse_resources(value: &Value) -> Vec<Resource> {
    let mut out = Vec::new();
    let list = match value.get("resources").and_then(Value::as_array) {
        Some(found) => found,
        None => return out,
    };
    for item in list {
        out.push(Resource {
            id: text(item, "id"),
            name: text(item, "name"),
            max_units: number(item, "max_units", 100.0),
            hours_per_day: None,
            unavailable: Vec::new(),
        });
    }
    out
}

fn parse_assignments(value: &Value) -> Vec<Assignment> {
    let mut out = Vec::new();
    let list = match value.get("assignments").and_then(Value::as_array) {
        Some(found) => found,
        None => return out,
    };
    for item in list {
        out.push(Assignment {
            id: text(item, "id"),
            task_id: text(item, "task_id"),
            resource_id: text(item, "resource_id"),
            units: number(item, "units", 0.0),
            work_hours: number(item, "work_hours", 0.0),
            start_date: text(item, "start_date"),
            end_date: text(item, "end_date"),
        });
    }
    out
}

pub struct Fixture {
    pub tasks: Vec<Task>,
    pub resources: Vec<Resource>,
    pub assignments: Vec<Assignment>,
    pub working_days: Vec<String>,
    pub hours_per_day: f64,
    pub project_start: String,
    pub ana: String,
    pub design: String,
    pub build: String,
    pub launch: String,
    pub review: String,
}

pub fn fixture() -> Option<Fixture> {
    let raw = read("botui/ui/suite/tests/fixtures/project/load_4088.json");
    let value: Value = serde_json::from_str(&raw).ok()?;
    let tasks = parse_tasks(&value);
    let resources = parse_resources(&value);
    let assignments = parse_assignments(&value);
    let mut working_days = Vec::new();
    if let Some(days) = value.get("working_days").and_then(Value::as_array) {
        for day in days {
            if let Some(name) = day.as_str() {
                working_days.push(name.to_string());
            }
        }
    }
    if resources.is_empty() || tasks.len() < 4 {
        return None;
    }
    Some(Fixture {
        ana: resources[0].id.clone(),
        design: tasks[0].id.clone(),
        build: tasks[1].id.clone(),
        launch: tasks[2].id.clone(),
        review: tasks[3].id.clone(),
        tasks,
        resources,
        assignments,
        working_days,
        hours_per_day: number(&value, "hours_per_day", 8.0),
        project_start: text(&value, "project_start"),
    })
}

pub fn options_for(fx: &Fixture) -> Options {
    Options {
        revision: Some("rev-1".to_string()),
        working_days: Some(fx.working_days.clone()),
        hours_per_day: Some(fx.hours_per_day),
        project_start: Some(fx.project_start.clone()),
        holidays: Vec::new(),
    }
}

pub fn row_on<'a>(model: &'a Model, date: &str) -> Option<&'a LoadRow> {
    model.rows.iter().find(|row| row.date == date)
}

pub fn move_request(task_id: &str, to_date: &str) -> MoveRequest {
    MoveRequest {
        task_id: Some(task_id.to_string()),
        to_date: Some(to_date.to_string()),
        ..MoveRequest::default()
    }
}

pub fn review_preview(fx: &Fixture) -> Option<Preview> {
    preview_move(
        &fx.tasks,
        &fx.resources,
        &fx.assignments,
        &options_for(fx),
        &move_request(&fx.review, TUESDAY),
    )
}

pub fn day_of(date: &str) -> i64 {
    match parse_day(date) {
        Some(value) => value,
        None => 0,
    }
}
