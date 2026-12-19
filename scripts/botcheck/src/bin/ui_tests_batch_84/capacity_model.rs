use std::collections::HashSet;

pub fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = year - (if month <= 2 { 1 } else { 0 });
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400;
    let adjusted = month + (if month > 2 { -3 } else { 9 });
    let doy = (153 * adjusted + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub fn parse_day(value: &str) -> Option<i64> {
    let parts: Vec<&str> = value.split('-').collect();
    if parts.len() != 3 {
        return None;
    }
    let year = parts[0].parse::<i64>().ok()?;
    let month = parts[1].parse::<i64>().ok()?;
    let day = parts[2].parse::<i64>().ok()?;
    Some(days_from_civil(year, month, day))
}

pub fn day_iso(days: i64) -> String {
    let z = days + 719468;
    let era = (if z >= 0 { z } else { z - 146096 }) / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + (if mp < 10 { 3 } else { -9 });
    let year = y + (if m <= 2 { 1 } else { 0 });
    format!("{year:04}-{m:02}-{d:02}")
}

pub fn start_of_week(day: i64) -> i64 {
    let weekday = (day + 3).rem_euclid(7);
    day - weekday
}

pub fn is_weekday(day: i64) -> bool {
    (day + 3).rem_euclid(7) < 5
}

pub fn business_days(from: i64, to: i64) -> i64 {
    let mut days = 0;
    let mut cursor = from;
    while cursor <= to {
        if is_weekday(cursor) {
            days += 1;
        }
        cursor += 1;
    }
    days
}

pub fn round_hours(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

#[derive(Clone)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub status: String,
    pub estimated_hours: Option<f64>,
    pub actual_hours: Option<f64>,
    pub due_date: Option<String>,
    pub occurrence_id: Option<String>,
    pub recurrence_id: Option<String>,
}

impl Task {
    pub fn new(id: &str) -> Self {
        Self {
            id: id.to_string(),
            title: String::new(),
            status: "todo".to_string(),
            estimated_hours: None,
            actual_hours: None,
            due_date: Some("2026-12-16".to_string()),
            occurrence_id: None,
            recurrence_id: None,
        }
    }
}

#[derive(Clone)]
pub struct TimeOff {
    pub person_id: Option<String>,
    pub status: String,
    pub date: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub hours: Option<f64>,
    pub hours_requested: Option<f64>,
}

#[derive(Clone)]
pub struct Proposal {
    pub hours: f64,
    pub weeks: usize,
    pub per_week: Option<Vec<f64>>,
}

pub struct Input {
    pub week_start: String,
    pub working_hours: f64,
    pub weeks: usize,
    pub time_off_hours: f64,
    pub carryover_hours: f64,
    pub blocked_policy: String,
    pub person_id: String,
    pub time_off: Vec<TimeOff>,
    pub tasks: Vec<Task>,
    pub unassigned: Vec<Task>,
    pub proposal: Option<Proposal>,
}

impl Input {
    pub fn new(working_hours: f64) -> Self {
        Self {
            week_start: "2026-12-14".to_string(),
            working_hours,
            weeks: 1,
            time_off_hours: 0.0,
            carryover_hours: 0.0,
            blocked_policy: "reserve".to_string(),
            person_id: String::new(),
            time_off: Vec::new(),
            tasks: Vec::new(),
            unassigned: Vec::new(),
            proposal: None,
        }
    }
}

#[derive(Clone, Default)]
pub struct Row {
    pub capacity: f64,
    pub committed: f64,
    pub blocked: f64,
    pub blocked_count: usize,
    pub unknown_count: usize,
    pub proposed: f64,
    pub projected: f64,
    pub free: f64,
    pub free_after: f64,
    pub over: f64,
}

#[derive(Clone, Default)]
pub struct Unassigned {
    pub count: usize,
    pub hours: f64,
    pub unknown_count: usize,
}

pub struct Output {
    pub weeks: Vec<Row>,
    pub totals: Row,
    pub unassigned: Unassigned,
    pub blocked_policy: String,
}

pub fn task_identity(task: &Task) -> String {
    if let Some(occ) = &task.occurrence_id {
        return format!("occ:{occ}");
    }
    let due = task.due_date.as_deref().and_then(parse_day);
    if let Some(series) = &task.recurrence_id {
        let day = due.map(day_iso).unwrap_or_default();
        return format!("series:{series}:{day}");
    }
    if !task.id.is_empty() {
        return format!("id:{}", task.id);
    }
    let day = due.map(day_iso).unwrap_or_default();
    format!("title:{}:{day}", task.title)
}

pub fn dedupe(tasks: &[Task]) -> Vec<Task> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for task in tasks {
        let identity = task_identity(task);
        if identity.is_empty() || !seen.insert(identity) {
            continue;
        }
        out.push(task.clone());
    }
    out
}

pub fn status_of(task: &Task) -> String {
    task.status.to_lowercase()
}

pub fn is_done(task: &Task) -> bool {
    matches!(
        status_of(task).as_str(),
        "done" | "complete" | "completed" | "resolved" | "canceled" | "cancelled"
    )
}

pub fn is_blocked(task: &Task) -> bool {
    matches!(
        status_of(task).as_str(),
        "blocked" | "failed" | "error" | "awaiting" | "waiting" | "pending_approval"
    )
}

pub fn remaining_hours(task: &Task) -> Option<f64> {
    let estimated = match task.estimated_hours {
        Some(value) if value.is_finite() && value > 0.0 => value,
        _ => return None,
    };
    let actual = task.actual_hours.unwrap_or(0.0).clamp(0.0, estimated);
    Some(round_hours(estimated - actual))
}

pub fn time_off_for_week(time_off: &[TimeOff], person_id: &str, week_start: i64, weekly_hours: f64) -> f64 {
    let mut total = 0.0;
    if time_off.is_empty() || person_id.is_empty() {
        return total;
    }
    let week_end = week_start + 7;
    for entry in time_off {
        if let Some(pid) = &entry.person_id {
            if pid.as_str() != person_id {
                continue;
            }
        }
        let status = entry.status.to_lowercase();
        if !status.is_empty() && status != "approved" {
            continue;
        }
        let requested = entry.hours_requested.unwrap_or(f64::NAN);
        let start = entry
            .start_date
            .as_deref()
            .and_then(parse_day)
            .or_else(|| entry.date.as_deref().and_then(parse_day));
        let finish = entry.end_date.as_deref().and_then(parse_day).or(start);
        if let (Some(start_day), Some(finish_day)) = (start, finish) {
            let from = start_day.max(week_start);
            let to = finish_day.min(week_end - 1);
            if to >= from {
                let total_days = business_days(start_day, finish_day);
                let overlap_days = business_days(from, to);
                if requested.is_finite() && requested > 0.0 {
                    if total_days > 0 {
                        total += requested * (overlap_days as f64 / total_days as f64);
                    } else {
                        total += requested;
                    }
                } else {
                    total += overlap_days as f64 * (weekly_hours / 5.0);
                }
                continue;
            }
        }
        if let Some(date_text) = &entry.date {
            if let Some(date_day) = parse_day(date_text) {
                if start_of_week(date_day) == week_start {
                    total += entry.hours.unwrap_or(0.0);
                }
            }
        }
    }
    round_hours(total.max(0.0))
}

pub fn week_index_for(task: &Task, base: i64, weeks: usize) -> Option<usize> {
    if weeks == 0 {
        return None;
    }
    let due = match task.due_date.as_deref().and_then(parse_day) {
        Some(value) => value,
        None => return Some(0),
    };
    if due < base {
        return Some(0);
    }
    for index in 0..weeks {
        if due < base + (index as i64) * 7 + 7 {
            return Some(index);
        }
    }
    None
}

pub fn compute(input: &Input) -> Output {
    let base = parse_day(&input.week_start).map(start_of_week).unwrap_or(0);
    let count = input.weeks.clamp(1, 4);
    let mut weeks: Vec<Row> = Vec::new();
    for index in 0..count {
        let week_start = base + (index as i64) * 7;
        let mut off = if index == 0 { input.time_off_hours.max(0.0) } else { 0.0 };
        off += time_off_for_week(&input.time_off, &input.person_id, week_start, input.working_hours);
        let carryover = if index == 0 { input.carryover_hours.max(0.0) } else { 0.0 };
        weeks.push(Row {
            capacity: round_hours((input.working_hours - off).max(0.0)),
            committed: carryover,
            projected: carryover,
            ..Row::default()
        });
    }
    let policy = if input.blocked_policy == "exclude" { "exclude" } else { "reserve" };
    for task in dedupe(&input.tasks) {
        if is_done(&task) {
            continue;
        }
        let index = match week_index_for(&task, base, count) {
            Some(value) => value,
            None => continue,
        };
        let remaining = match remaining_hours(&task) {
            Some(value) => value,
            None => {
                weeks[index].unknown_count += 1;
                continue;
            }
        };
        if is_blocked(&task) {
            weeks[index].blocked = round_hours(weeks[index].blocked + remaining);
            weeks[index].blocked_count += 1;
            if policy == "exclude" {
                continue;
            }
        }
        weeks[index].committed = round_hours(weeks[index].committed + remaining);
    }
    let mut proposed: Vec<f64> = vec![0.0; count];
    if let Some(proposal) = &input.proposal {
        if let Some(explicit) = &proposal.per_week {
            for (index, value) in explicit.iter().enumerate() {
                if index < proposed.len() {
                    proposed[index] = value.max(0.0);
                }
            }
        } else if proposal.hours > 0.0 {
            let span = proposal.weeks.clamp(1, count);
            let share = proposal.hours / span as f64;
            for index in 0..span {
                proposed[index] = share;
            }
        }
    }
    for (index, row) in weeks.iter_mut().enumerate() {
        row.committed = round_hours(row.committed);
        row.proposed = round_hours(proposed[index]);
        row.projected = round_hours(row.committed + row.proposed);
        row.free = round_hours((row.capacity - row.committed).max(0.0));
        row.free_after = round_hours((row.capacity - row.projected).max(0.0));
        row.over = round_hours((row.projected - row.capacity).max(0.0));
    }
    let totals = Row {
        capacity: round_hours(weeks.iter().map(|row| row.capacity).sum()),
        committed: round_hours(weeks.iter().map(|row| row.committed).sum()),
        blocked: round_hours(weeks.iter().map(|row| row.blocked).sum()),
        blocked_count: weeks.iter().map(|row| row.blocked_count).sum(),
        unknown_count: weeks.iter().map(|row| row.unknown_count).sum(),
        proposed: round_hours(weeks.iter().map(|row| row.proposed).sum()),
        projected: round_hours(weeks.iter().map(|row| row.projected).sum()),
        free: round_hours(weeks.iter().map(|row| row.free).sum()),
        free_after: round_hours(weeks.iter().map(|row| row.free_after).sum()),
        over: round_hours(weeks.iter().map(|row| row.over).sum()),
    };
    let mut unassigned = Unassigned::default();
    for task in dedupe(&input.unassigned) {
        if is_done(&task) || week_index_for(&task, base, count).is_none() {
            continue;
        }
        unassigned.count += 1;
        match remaining_hours(&task) {
            Some(hours) => unassigned.hours = round_hours(unassigned.hours + hours),
            None => unassigned.unknown_count += 1,
        }
    }
    Output {
        weeks,
        totals,
        unassigned,
        blocked_policy: policy.to_string(),
    }
}
pub fn format_hours(value: f64) -> String {
    let rounded = round_hours(value);
    if (rounded - rounded.round()).abs() < 1e-9 {
        format!("{}h", rounded.round() as i64)
    } else {
        format!("{rounded}h")
    }
}

pub fn describe_lines(output: &Output, include_unassigned: bool) -> Vec<String> {
    let mut lines = Vec::new();
    for (index, week) in output.weeks.iter().enumerate() {
        lines.push(format!(
            "week {} | {} available | {} committed | {} free | {} over | {} task(s) without estimate",
            index + 1,
            format_hours(week.capacity),
            format_hours(week.committed),
            format_hours(week.free),
            format_hours(week.over),
            week.unknown_count
        ));
    }
    if include_unassigned {
        lines.push(format!(
            "unassigned | {} unassigned task(s) | {}h | {} without estimate",
            output.unassigned.count,
            format_hours(output.unassigned.hours).trim_end_matches('h'),
            output.unassigned.unknown_count
        ));
    }
    lines
}

