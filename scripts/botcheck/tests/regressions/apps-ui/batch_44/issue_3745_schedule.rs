use std::collections::BTreeSet;

pub fn day_number(value: &str) -> Option<i64> {
    let parts: Vec<&str> = value.split('-').collect();
    if parts.len() != 3 {
        return None;
    }
    let year = parts[0].parse::<i64>().ok()?;
    let month = parts[1].parse::<u32>().ok()?;
    let day = parts[2].parse::<u32>().ok()?;
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if month > 2 {
        month as i64 - 3
    } else {
        month as i64 + 9
    };
    let doy = (153 * mp + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146097 + doe - 719468)
}

pub fn date_from_day(day: i64) -> String {
    let z = day + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day_of_month = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    if month <= 2 {
        year += 1;
    }
    format!("{year:04}-{month:02}-{day_of_month:02}")
}

pub fn add_days(start: &str, days: i32) -> String {
    match day_number(start) {
        Some(day) => date_from_day(day + days as i64),
        None => start.to_string(),
    }
}

pub fn weekday_of(day: i64) -> u32 {
    (day + 4).rem_euclid(7) as u32
}

#[derive(Clone, Debug)]
pub struct Calendar {
    working_days: Vec<u32>,
    holidays: BTreeSet<i64>,
}

fn weekday_index(raw: &str) -> Option<u32> {
    let key = raw.trim().to_lowercase();
    let day = match key.as_str() {
        "sun" | "sunday" => 0,
        "mon" | "monday" => 1,
        "tue" | "tues" | "tuesday" => 2,
        "wed" | "wednesday" => 3,
        "thu" | "thur" | "thurs" | "thursday" => 4,
        "fri" | "friday" => 5,
        "sat" | "saturday" => 6,
        "0" => 0,
        "1" => 1,
        "2" => 2,
        "3" => 3,
        "4" => 4,
        "5" => 5,
        "6" => 6,
        "7" => 0,
        _ => return None,
    };
    Some(day)
}

impl Calendar {
    pub fn create(working_days: Option<&[&str]>, holidays: &[&str]) -> Self {
        let declared: Vec<&str> = match working_days {
            Some(days) => days.to_vec(),
            None => vec!["1", "2", "3", "4", "5"],
        };
        let mut normalized = Vec::new();
        for entry in declared {
            if let Some(day) = weekday_index(entry) {
                if !normalized.contains(&day) {
                    normalized.push(day);
                }
            }
        }
        if normalized.is_empty() {
            normalized = vec![0, 1, 2, 3, 4, 5, 6];
        }
        normalized.sort_unstable();
        let mut holiday_set = BTreeSet::new();
        for entry in holidays {
            if let Some(day) = day_number(entry) {
                holiday_set.insert(day);
            }
        }
        Self {
            working_days: normalized,
            holidays: holiday_set,
        }
    }

    pub fn seven_day() -> Self {
        Self::create(Some(&["0", "1", "2", "3", "4", "5", "6"]), &[])
    }

    pub fn is_working(&self, day: i64) -> bool {
        self.working_days.contains(&weekday_of(day)) && !self.holidays.contains(&day)
    }

    pub fn next_working(&self, day: i64) -> i64 {
        let mut cursor = day;
        let mut guard = 0i32;
        while !self.is_working(cursor) && guard < 7320 {
            cursor += 1;
            guard += 1;
        }
        cursor
    }

    pub fn prev_working(&self, day: i64) -> i64 {
        let mut cursor = day;
        let mut guard = 0i32;
        while !self.is_working(cursor) && guard < 7320 {
            cursor -= 1;
            guard += 1;
        }
        cursor
    }

    pub fn snap(&self, day: i64) -> i64 {
        if self.is_working(day) {
            day
        } else {
            self.next_working(day)
        }
    }

    pub fn shift(&self, day: i64, delta: i32) -> i64 {
        let step: i64 = if delta >= 0 { 1 } else { -1 };
        let mut cursor = if self.is_working(day) {
            day
        } else if step > 0 {
            self.next_working(day)
        } else {
            self.prev_working(day)
        };
        let mut remaining = delta.abs() as i64;
        let mut guard = 0i32;
        while remaining > 0 && guard < 7320 {
            cursor += step;
            cursor = if step > 0 {
                self.next_working(cursor)
            } else {
                self.prev_working(cursor)
            };
            remaining -= 1;
            guard += 1;
        }
        cursor
    }

    pub fn count_working_days(&self, from: i64, to: i64) -> i64 {
        if to <= from {
            return 0;
        }
        let mut count = 0i64;
        let mut cursor = from;
        let mut guard = 0i32;
        while cursor < to && guard < 7320 {
            if self.is_working(cursor) {
                count += 1;
            }
            cursor += 1;
            guard += 1;
        }
        count
    }
}

#[derive(Clone, Debug)]
pub struct Dep {
    pub predecessor_id: String,
    pub dependency_type: String,
    pub lag_days: i32,
}

impl Dep {
    pub fn new(predecessor_id: &str, dependency_type: &str, lag_days: i32) -> Self {
        Self {
            predecessor_id: predecessor_id.to_string(),
            dependency_type: dependency_type.to_string(),
            lag_days,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Task {
    pub id: String,
    pub name: String,
    pub start_date: String,
    pub end_date: String,
    pub duration_days: i32,
    pub dependencies: Vec<Dep>,
    pub is_milestone: bool,
}

pub fn task(id: &str, start: &str, duration: i32, deps: Vec<Dep>) -> Task {
    task_with_milestone(id, start, duration, deps, false)
}

pub fn task_with_milestone(
    id: &str,
    start: &str,
    duration: i32,
    deps: Vec<Dep>,
    is_milestone: bool,
) -> Task {
    let end = add_days(start, i32::max(0, duration - 1));
    Task {
        id: id.to_string(),
        name: id.to_uppercase(),
        start_date: start.to_string(),
        end_date: end,
        duration_days: duration,
        dependencies: deps,
        is_milestone,
    }
}

pub fn normalize_type(value: &str) -> String {
    let lower = value.trim().to_lowercase();
    let mut key = String::new();
    let mut previous_sep = false;
    for ch in lower.chars() {
        if ch == '-' || ch.is_whitespace() {
            if !previous_sep {
                key.push('_');
            }
            previous_sep = true;
        } else {
            key.push(ch);
            previous_sep = false;
        }
    }
    match key.as_str() {
        "finish_to_start" | "fs" | "finishstart" => "finish_to_start".to_string(),
        "start_to_start" | "ss" | "startstart" => "start_to_start".to_string(),
        "finish_to_finish" | "ff" | "finishfinish" => "finish_to_finish".to_string(),
        "start_to_finish" | "sf" | "startfinish" => "start_to_finish".to_string(),
        _ => "finish_to_start".to_string(),
    }
}

pub fn signed_lag(value: i32) -> String {
    if value == 0 {
        "0".to_string()
    } else if value > 0 {
        format!("+{value}")
    } else {
        format!("{value}")
    }
}

fn type_code(value: &str) -> &'static str {
    match normalize_type(value).as_str() {
        "start_to_start" => "SS",
        "finish_to_finish" => "FF",
        "start_to_finish" => "SF",
        _ => "FS",
    }
}

fn endpoints(code: &str) -> (&'static str, &'static str) {
    match code {
        "SS" => ("start", "start"),
        "FF" => ("finish", "finish"),
        "SF" => ("start", "finish"),
        _ => ("finish", "start"),
    }
}

pub struct Layout {
    pub range_start: i64,
    pub px_per_day: f64,
    pub row_height: f64,
    pub pred_index: f64,
    pub succ_index: f64,
}

pub struct LinkGeometry {
    pub x1: f64,
    pub x2: f64,
    pub y1: f64,
    pub y2: f64,
    pub label: String,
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

pub fn link_geometry(
    pred: &Task,
    succ: &Task,
    dependency_type: &str,
    lag_days: i32,
    layout: &Layout,
) -> LinkGeometry {
    let code = type_code(dependency_type);
    let (from, to) = endpoints(code);
    let endpoint_x = |endpoint: &str, task: &Task| -> f64 {
        let start = task_start_day(task).unwrap_or(layout.range_start);
        let mut end = task_end_day(task).unwrap_or(start);
        if end < start {
            end = start;
        }
        if endpoint == "start" {
            (start - layout.range_start) as f64 * layout.px_per_day
        } else {
            (end - layout.range_start + 1) as f64 * layout.px_per_day
        }
    };
    let label = if lag_days == 0 {
        code.to_string()
    } else {
        format!("{code} {}", signed_lag(lag_days))
    };
    LinkGeometry {
        x1: endpoint_x(from, pred),
        x2: endpoint_x(to, succ),
        y1: layout.pred_index * layout.row_height + layout.row_height / 2.0,
        y2: layout.succ_index * layout.row_height + layout.row_height / 2.0,
        label,
    }
}
