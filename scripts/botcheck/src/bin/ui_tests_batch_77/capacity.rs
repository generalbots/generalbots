//! Rust port of the Tasks weekly capacity model and preview view (#4111).

use crate::common::{date_to_days, iso_day, weekday};
use serde_json::Value;
use std::collections::BTreeSet;

const DEFAULT_WORKING_HOURS: f64 = 40.0;
const DONE_STATUS: [&str; 7] = ["done", "complete", "completed", "resolved", "canceled", "cancelled", "closed"];
const BLOCKED_STATUS: [&str; 6] = ["blocked", "failed", "error", "awaiting", "waiting", "pending_approval"];

#[derive(Clone, Debug, Default)]
pub struct WeekBase {
    pub index: usize,
    pub start: i32,
    pub end: i32,
    pub working_hours: f64,
    pub time_off_hours: f64,
    pub capacity: f64,
    pub carryover_hours: f64,
}

#[derive(Clone, Debug, Default)]
pub struct WeekRow {
    pub start: i32,
    pub end: i32,
    pub capacity: f64,
    pub time_off_hours: f64,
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

#[derive(Clone, Debug, Default)]
pub struct Totals {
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

#[derive(Clone, Debug, Default)]
pub struct Unassigned {
    pub count: usize,
    pub hours: f64,
    pub unknown_count: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Preview {
    pub weeks: Vec<WeekRow>,
    pub totals: Totals,
    pub unassigned: Unassigned,
    pub blocked_policy: String,
}

fn num(value: Option<&Value>, fallback: f64) -> f64 {
    match value {
        Some(Value::Number(number)) => match number.as_f64() {
            Some(parsed) if parsed.is_finite() => parsed,
            _ => fallback,
        },
        Some(Value::String(text)) => match text.parse::<f64>() {
            Ok(parsed) if parsed.is_finite() => parsed,
            _ => fallback,
        },
        Some(Value::Bool(flag)) => {
            if *flag {
                1.0
            } else {
                0.0
            }
        }
        _ => fallback,
    }
}

fn round_hours(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

fn clamp(value: f64, low: f64, high: f64) -> f64 {
    value.max(low).min(high)
}

fn str_field(task: &Value, names: &[&str]) -> String {
    for name in names {
        if let Some(text) = task.get(*name).and_then(Value::as_str) {
            if !text.is_empty() {
                return text.to_string();
            }
        }
    }
    String::new()
}

fn status_of(task: &Value) -> String {
    let status = str_field(task, &["status", "state"]);
    status.to_lowercase()
}

fn is_done(task: &Value) -> bool {
    DONE_STATUS.contains(&status_of(task).as_str())
}

fn is_blocked(task: &Value) -> bool {
    BLOCKED_STATUS.contains(&status_of(task).as_str())
}

fn remaining_hours(task: &Value) -> Option<f64> {
    let estimated = num(task.get("estimated_hours"), f64::NAN);
    if !estimated.is_finite() || estimated <= 0.0 {
        return None;
    }
    let actual = clamp(num(task.get("actual_hours"), 0.0), 0.0, estimated);
    Some(round_hours(estimated - actual))
}

pub fn task_identity(task: &Value) -> String {
    let occurrence = str_field(task, &["occurrence_id", "occurrenceId"]);
    if !occurrence.is_empty() {
        return format!("occ:{occurrence}");
    }
    let due = str_field(task, &["due_date"]);
    let due_day = date_to_days(&due);
    let series = str_field(task, &["recurrence_id", "recurrenceId", "series_id", "seriesId"]);
    if !series.is_empty() {
        let day = due_day.map(iso_day).unwrap_or_default();
        return format!("series:{series}:{day}");
    }
    let id = str_field(task, &["id"]);
    if !id.is_empty() {
        return format!("id:{id}");
    }
    let title = str_field(task, &["title"]);
    let day = due_day.map(iso_day).unwrap_or_default();
    format!("title:{title}:{day}")
}

fn dedupe(tasks: Option<&Vec<Value>>) -> Vec<Value> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    if let Some(list) = tasks {
        for task in list {
            let identity = task_identity(task);
            if identity.is_empty() || !seen.insert(identity) {
                continue;
            }
            out.push(task.clone());
        }
    }
    out
}

pub fn weekly_hours_for(person: &Value) -> f64 {
    let fields = person.get("custom_fields");
    let value = fields.and_then(|fields| {
        ["weekly_hours", "working_hours", "hours_per_week"]
            .iter()
            .find_map(|name| fields.get(*name))
    });
    let hours = num(value, f64::NAN);
    if hours.is_finite() && hours > 0.0 && hours <= 168.0 {
        round_hours(hours)
    } else {
        DEFAULT_WORKING_HOURS
    }
}

fn start_of_week(value: &str) -> i32 {
    let day = date_to_days(value).unwrap_or(0);
    let offset = (weekday(day) + 6) % 7;
    day - offset
}

fn business_days(from: i32, to: i32) -> i32 {
    let mut count = 0;
    let mut day = from;
    while day <= to {
        let week = weekday(day);
        if week != 0 && week != 6 {
            count += 1;
        }
        day += 1;
    }
    count
}

fn time_off_for_week(
    time_off: Option<&Vec<Value>>,
    person_id: &str,
    week_start: i32,
    weekly_hours: f64,
) -> f64 {
    let mut total = 0.0;
    let Some(entries) = time_off else {
        return 0.0;
    };
    if person_id.is_empty() {
        return 0.0;
    }
    let end = week_start + 7;
    for entry in entries {
        let entry_person = str_field(entry, &["person_id"]);
        if !entry_person.is_empty() && entry_person != person_id {
            continue;
        }
        let status = str_field(entry, &["status"]).to_lowercase();
        if !status.is_empty() && status != "approved" {
            continue;
        }
        let hours = num(entry.get("hours_requested"), f64::NAN);
        let start_text = str_field(entry, &["start_date"]);
        let date_text = str_field(entry, &["date"]);
        let start = date_to_days(&start_text).or_else(|| date_to_days(&date_text));
        let finish_text = str_field(entry, &["end_date"]);
        let finish = date_to_days(&finish_text).or(start);
        if let (Some(start_day), Some(finish_day)) = (start, finish) {
            let from = week_start.max(start_day);
            let to = if finish_day >= end { end - 1 } else { finish_day };
            if to >= from {
                let total_days = business_days(start_day, finish_day);
                let overlap_days = business_days(from, to);
                if hours.is_finite() && hours > 0.0 {
                    total += if total_days > 0 {
                        hours * (overlap_days as f64 / total_days as f64)
                    } else {
                        hours
                    };
                } else {
                    total += overlap_days as f64 * (weekly_hours / 5.0);
                }
                continue;
            }
        }
        let week_field = str_field(entry, &["weekStart"]);
        if !week_field.is_empty() && iso_day(week_start) == week_field {
            total += num(entry.get("hours"), 0.0);
        } else if !date_text.is_empty() {
            if let Some(date_day) = date_to_days(&date_text) {
                if iso_day(start_of_week(&iso_day(date_day))) == iso_day(week_start) {
                    total += num(entry.get("hours"), 0.0);
                }
            }
        }
    }
    round_hours(total.max(0.0))
}

pub fn build_weeks(input: &Value) -> Vec<WeekBase> {
    let week_start = str_field(input, &["weekStart"]);
    let base = start_of_week(&week_start);
    let count = clamp(num(input.get("weeks"), 1.0).round(), 1.0, 4.0) as usize;
    let working = num(input.get("workingHours"), DEFAULT_WORKING_HOURS).max(0.0);
    let per_week = match input.get("workingHoursByWeek") {
        Some(Value::Array(items)) => items.clone(),
        _ => Vec::new(),
    };
    let time_off = input.get("timeOff").and_then(Value::as_array);
    let person_id = str_field(input, &["personId"]);
    let mut weeks = Vec::new();
    for index in 0..count {
        let start = base + index as i32 * 7;
        let hours = num(per_week.get(index), working).max(0.0);
        let mut off = if index == 0 {
            num(input.get("timeOffHours"), 0.0).max(0.0)
        } else {
            0.0
        };
        off += time_off_for_week(time_off, &person_id, start, hours);
        weeks.push(WeekBase {
            index,
            start,
            end: start + 7,
            working_hours: round_hours(hours),
            time_off_hours: round_hours(off.min(hours)),
            capacity: round_hours((hours - off).max(0.0)),
            carryover_hours: if index == 0 {
                num(input.get("carryoverHours"), 0.0).max(0.0)
            } else {
                0.0
            },
        });
    }
    weeks
}

fn week_index_for(task: &Value, weeks: &[WeekBase]) -> i32 {
    if weeks.is_empty() {
        return -1;
    }
    let due_text = str_field(task, &["due_date"]);
    let Some(due) = date_to_days(&due_text) else {
        return 0;
    };
    if due < weeks[0].start {
        return 0;
    }
    for (index, week) in weeks.iter().enumerate() {
        if due < week.end {
            return index as i32;
        }
    }
    -1
}

fn proposal_per_week(proposal: Option<&Value>, length: usize) -> Vec<f64> {
    let mut out = vec![0.0; length];
    let Some(proposal) = proposal else {
        return out;
    };
    let hours = num(proposal.get("hours"), 0.0).max(0.0);
    if let Some(Value::Array(explicit)) = proposal.get("perWeek") {
        for index in 0..length.min(explicit.len()) {
            out[index] = num(explicit.get(index), 0.0).max(0.0);
        }
        return out;
    }
    if hours == 0.0 {
        return out;
    }
    let span = clamp(num(proposal.get("weeks"), 1.0).round(), 1.0, length as f64) as usize;
    let share = hours / span as f64;
    for item in out.iter_mut().take(span) {
        *item = share;
    }
    out
}

pub fn compute(input: &Value) -> Preview {
    let weeks = build_weeks(input);
    let mut rows: Vec<WeekRow> = weeks
        .iter()
        .map(|week| WeekRow {
            start: week.start,
            end: week.end,
            capacity: week.capacity,
            time_off_hours: week.time_off_hours,
            committed: week.carryover_hours,
            projected: week.carryover_hours,
            ..WeekRow::default()
        })
        .collect();
    let policy = if str_field(input, &["blockedPolicy"]) == "exclude" {
        "exclude"
    } else {
        "reserve"
    };
    let tasks = input.get("tasks").and_then(Value::as_array);
    for task in dedupe(tasks) {
        if is_done(&task) {
            continue;
        }
        let index = week_index_for(&task, &weeks);
        if index < 0 {
            continue;
        }
        let row = &mut rows[index as usize];
        let Some(remaining) = remaining_hours(&task) else {
            row.unknown_count += 1;
            continue;
        };
        if is_blocked(&task) {
            row.blocked = round_hours(row.blocked + remaining);
            row.blocked_count += 1;
            if policy == "exclude" {
                continue;
            }
        }
        row.committed = round_hours(row.committed + remaining);
    }
    let proposed = proposal_per_week(input.get("proposal"), weeks.len());
    for (index, row) in rows.iter_mut().enumerate() {
        row.committed = round_hours(row.committed);
        row.proposed = round_hours(proposed[index]);
        row.projected = round_hours(row.committed + row.proposed);
        row.free = round_hours((row.capacity - row.committed).max(0.0));
        row.free_after = round_hours((row.capacity - row.projected).max(0.0));
        row.over = round_hours((row.projected - row.capacity).max(0.0));
    }
    let sum = |select: fn(&WeekRow) -> f64| -> f64 { round_hours(rows.iter().map(select).sum()) };
    let totals = Totals {
        capacity: sum(&|row| row.capacity),
        committed: sum(&|row| row.committed),
        blocked: sum(&|row| row.blocked),
        blocked_count: rows.iter().map(|row| row.blocked_count).sum(),
        unknown_count: rows.iter().map(|row| row.unknown_count).sum(),
        proposed: sum(&|row| row.proposed),
        projected: sum(&|row| row.projected),
        free: sum(&|row| row.free),
        free_after: sum(&|row| row.free_after),
        over: sum(&|row| row.over),
    };
    let mut unassigned = Unassigned::default();
    let unassigned_tasks = input.get("unassignedTasks").and_then(Value::as_array);
    for task in dedupe(unassigned_tasks) {
        if is_done(&task) || week_index_for(&task, &weeks) < 0 {
            continue;
        }
        unassigned.count += 1;
        match remaining_hours(&task) {
            Some(remaining) => unassigned.hours = round_hours(unassigned.hours + remaining),
            None => unassigned.unknown_count += 1,
        }
    }
    Preview {
        weeks: rows,
        totals,
        unassigned,
        blocked_policy: policy.to_string(),
    }
}

pub fn format_hours(value: f64) -> String {
    let rounded = round_hours(value);
    if (rounded.fract()).abs() < 1e-9 {
        format!("{}h", rounded as i64)
    } else {
        format!("{rounded}h")
    }
}

#[derive(Clone, Debug, Default)]
pub struct DescribeLine {
    pub kind: String,
    pub text: String,
    pub metrics: Vec<String>,
    pub projection: String,
    pub unknown: String,
    pub blocked: String,
}

pub fn describe(preview: &Preview, include_unassigned: bool) -> Vec<DescribeLine> {
    let mut lines = Vec::new();
    for (index, week) in preview.weeks.iter().enumerate() {
        let text = if index == 0 { "This week" } else { "Next week" };
        let projection = if week.proposed > 0.0 {
            format!(
                "After assigning {}: {} committed, {} over",
                format_hours(week.proposed),
                format_hours(week.projected),
                format_hours(week.over)
            )
        } else {
            String::new()
        };
        let unknown = if week.unknown_count > 0 {
            format!("{} task(s) without estimate", week.unknown_count)
        } else {
            String::new()
        };
        let blocked = if week.blocked_count > 0 {
            format!(
                "{} blocked task(s) \u{b7} {} reserved",
                week.blocked_count,
                format_hours(week.blocked)
            )
        } else {
            String::new()
        };
        lines.push(DescribeLine {
            kind: "week".to_string(),
            text: text.to_string(),
            metrics: vec![
                format!("{} available", format_hours(week.capacity)),
                format!("{} committed", format_hours(week.committed)),
                format!("{} free", format_hours(week.free)),
            ],
            projection,
            unknown,
            blocked,
        });
    }
    if preview.totals.proposed > 0.0 && preview.weeks.len() > 1 {
        lines.push(DescribeLine {
            kind: "total".to_string(),
            text: format!(
                "Over {} weeks: {} committed, {} over",
                preview.weeks.len(),
                format_hours(preview.totals.projected),
                format_hours(preview.totals.over)
            ),
            ..DescribeLine::default()
        });
    }
    if include_unassigned {
        let unassigned = &preview.unassigned;
        let mut text = format!("{} unassigned task(s)", unassigned.count);
        if unassigned.hours > 0.0 {
            text.push_str(&format!(
                " \u{b7} {} unassigned hours",
                format_hours(unassigned.hours)
            ));
        }
        if unassigned.unknown_count > 0 {
            text.push_str(&format!(
                " \u{b7} {} task(s) without estimate",
                unassigned.unknown_count
            ));
        }
        lines.push(DescribeLine {
            kind: "unassigned".to_string(),
            text,
            ..DescribeLine::default()
        });
    }
    lines
}

#[derive(Clone, Debug, Default)]
pub struct Candidate {
    pub id: String,
    pub label: String,
    pub free: f64,
    pub over: f64,
    pub unknown_count: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Rendered {
    pub text: String,
    pub candidate_roles: Vec<String>,
    pub candidate_ids: Vec<String>,
}

impl Rendered {
    pub fn click_candidate(&self, index: usize) -> Option<String> {
        self.candidate_ids.get(index).cloned()
    }
}

pub fn render(preview: &Preview, include_unassigned: bool, candidates: &[Candidate]) -> Rendered {
    let mut parts = Vec::new();
    for line in describe(preview, include_unassigned) {
        parts.push(line.text);
        parts.extend(line.metrics);
        if !line.projection.is_empty() {
            parts.push(line.projection);
        }
        if !line.unknown.is_empty() {
            parts.push(line.unknown);
        }
        if !line.blocked.is_empty() {
            parts.push(line.blocked);
        }
    }
    let mut roles = Vec::new();
    let mut ids = Vec::new();
    if !candidates.is_empty() {
        parts.push("Other people".to_string());
        for candidate in candidates {
            let mut value = format!(
                "{} free, {} over",
                format_hours(candidate.free),
                format_hours(candidate.over)
            );
            if candidate.unknown_count > 0 {
                value.push_str(&format!(
                    " \u{b7} {} task(s) without estimate",
                    candidate.unknown_count
                ));
            }
            parts.push(candidate.label.clone());
            parts.push(value);
            roles.push("listitem".to_string());
            ids.push(candidate.id.clone());
        }
    }
    Rendered {
        text: parts.join(" "),
        candidate_roles: roles,
        candidate_ids: ids,
    }
}
