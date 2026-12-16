//! Rust port of the HR timeline model and view state (#4108).

use crate::common::{add_days, date_to_days, iso_day, weekday};
use serde_json::Value;

#[derive(Clone, Debug)]
pub struct Employee {
    pub id: String,
    pub name: String,
    pub department: String,
    pub start_date: String,
}

#[derive(Clone, Debug, Default)]
pub struct Milestone {
    pub id: String,
    pub employee_id: String,
    pub kind: String,
    pub label: String,
    pub offset_days: Option<i64>,
    pub fixed_date: String,
    pub due_date: String,
    pub fixed: bool,
    pub owner_name: String,
    pub dependency_id: String,
    pub completed: bool,
    pub completed_owner_name: String,
    pub evidence_label: String,
    pub evidence_tab: String,
    pub source_unavailable: bool,
    pub shared: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub id: String,
    pub employee_id: String,
    pub employee_name: String,
    pub department: String,
    pub kind: String,
    pub label: String,
    pub due: Option<i32>,
    pub due_iso: String,
    pub fixed: bool,
    pub offset_days: Option<i64>,
    pub owner_name: String,
    pub previous_owner_name: String,
    pub dependency_id: String,
    pub dependency_label: String,
    pub completed: bool,
    pub completed_owner_name: String,
    pub evidence_label: String,
    pub evidence_tab: String,
    pub source_unavailable: bool,
    pub status: String,
    pub proposed_due_iso: Option<String>,
}

pub fn get_str(row: &Value, keys: &[&str]) -> String {
    for key in keys {
        if let Some(text) = row.get(*key).and_then(Value::as_str) {
            if !text.is_empty() {
                return text.to_string();
            }
        }
    }
    String::new()
}

fn get_i64(row: &Value, keys: &[&str]) -> Option<i64> {
    for key in keys {
        if let Some(value) = row.get(*key) {
            if let Some(number) = value.as_i64() {
                return Some(number);
            }
            if let Some(number) = value.as_u64() {
                if number <= i64::MAX as u64 {
                    return Some(number as i64);
                }
            }
            if let Some(text) = value.as_str() {
                if let Ok(number) = text.parse::<i64>() {
                    return Some(number);
                }
            }
        }
    }
    None
}

fn is_true(row: &Value, key: &str) -> bool {
    row.get(key).and_then(Value::as_bool) == Some(true)
}

pub fn normalize_employees(rows: &[Value]) -> Vec<Employee> {
    rows.iter()
        .filter_map(|row| {
            let id = get_str(row, &["id", "employee_id"]);
            if id.is_empty() {
                return None;
            }
            Some(Employee {
                id,
                name: get_str(row, &["name", "employee"]),
                department: get_str(row, &["department"]),
                start_date: get_str(row, &["startDate", "start_date", "hired_at", "hiredAt"]),
            })
        })
        .collect()
}

pub fn normalize_milestones(rows: &[Value]) -> Vec<Milestone> {
    rows.iter()
        .enumerate()
        .map(|(index, row)| {
            let id = get_str(row, &["id"]);
            let id = if id.is_empty() {
                format!("milestone-{index}")
            } else {
                id
            };
            let kind = get_str(row, &["kind", "type"]);
            let kind = if kind.is_empty() {
                "checkin".to_string()
            } else {
                kind
            };
            let visibility = get_str(row, &["visibility"]);
            let shared = visibility != "private" && kind != "recruiting";
            let completed_at = get_str(row, &["completedAt", "completed_at"]);
            let completed = is_true(row, "completed")
                || get_str(row, &["status"]) == "done"
                || !completed_at.is_empty();
            Milestone {
                id,
                employee_id: get_str(row, &["employeeId", "employee_id"]),
                fixed: is_true(row, "fixed") || kind == "appointment",
                kind,
                label: get_str(row, &["label"]),
                offset_days: get_i64(row, &["offsetDays", "offset_days"]),
                fixed_date: get_str(row, &["fixedDate", "fixed_date"]),
                due_date: get_str(row, &["dueDate", "due_date"]),
                owner_name: get_str(row, &["ownerName", "owner_name"]),
                dependency_id: get_str(row, &["dependencyId", "dependency_id"]),
                completed,
                completed_owner_name: get_str(row, &["completedOwnerName", "completed_owner_name"]),
                evidence_label: get_str(row, &["evidenceLabel", "evidence_label"]),
                evidence_tab: get_str(row, &["evidenceTab", "evidence_tab"]),
                source_unavailable: is_true(row, "sourceUnavailable")
                    || is_true(row, "source_unavailable"),
                shared,
            }
        })
        .collect()
}

fn derive_milestones(employee: &Employee) -> Vec<Milestone> {
    let prefix = employee.id.as_str();
    vec![
        derived(prefix, "week-1", 7, "", "First week check-in"),
        derived(prefix, "day-30", 30, &format!("{prefix}-week-1"), "30-day check-in"),
        derived(prefix, "day-90", 90, &format!("{prefix}-day-30"), "90-day review"),
    ]
}

fn derived(prefix: &str, suffix: &str, offset: i64, dependency: &str, label: &str) -> Milestone {
    Milestone {
        id: format!("{prefix}-{suffix}"),
        employee_id: prefix.to_string(),
        kind: if suffix == "day-90" { "review" } else { "checkin" }.to_string(),
        label: label.to_string(),
        offset_days: Some(offset),
        dependency_id: dependency.to_string(),
        shared: true,
        ..Milestone::default()
    }
}

fn is_working_day(day: i32, holidays: &[i32]) -> bool {
    let week = weekday(day);
    week != 0 && week != 6 && !holidays.contains(&day)
}

fn next_working_day(day: i32, holidays: &[i32]) -> i32 {
    let mut next = day;
    let mut guard = 0;
    while !is_working_day(next, holidays) && guard < 14 {
        next = add_days(next, 1);
        guard += 1;
    }
    next
}

fn resolve_due(milestone: &Milestone, start: Option<i32>, holidays: &[i32]) -> Option<(i32, bool)> {
    if !milestone.fixed_date.is_empty() {
        if let Some(fixed) = date_to_days(&milestone.fixed_date) {
            return Some((fixed, true));
        }
    }
    if let Some(stated) = date_to_days(&milestone.due_date) {
        return Some((stated, milestone.fixed));
    }
    let start = start?;
    let offset = milestone.offset_days?;
    Some((next_working_day(add_days(start, offset as i32), holidays), false))
}

fn status_of(entry: &Entry, today: i32, dependency_completed: Option<bool>) -> String {
    if entry.completed {
        return "completed".to_string();
    }
    if entry.source_unavailable {
        return "source_unavailable".to_string();
    }
    if !entry.dependency_id.is_empty() && dependency_completed == Some(false) {
        return "waiting".to_string();
    }
    let Some(due) = entry.due else {
        return "waiting".to_string();
    };
    let diff = due - today;
    if diff < 0 {
        return "overdue".to_string();
    }
    if diff <= 7 {
        return "due_soon".to_string();
    }
    if entry.owner_name.is_empty() {
        return "unassigned".to_string();
    }
    "upcoming".to_string()
}

fn make_entry(milestone: &Milestone, employee: &Employee, today: i32, holidays: &[i32]) -> Entry {
    let resolved = resolve_due(milestone, date_to_days(&employee.start_date), holidays);
    let due = resolved.map(|item| item.0);
    let fixed = resolved.map(|item| item.1).unwrap_or(false);
    let completed = milestone.completed && !milestone.source_unavailable;
    let owner_name = if completed && !milestone.completed_owner_name.is_empty() {
        milestone.completed_owner_name.clone()
    } else {
        milestone.owner_name.clone()
    };
    let mut entry = Entry {
        id: milestone.id.clone(),
        employee_id: employee.id.clone(),
        employee_name: employee.name.clone(),
        department: employee.department.clone(),
        kind: milestone.kind.clone(),
        label: milestone.label.clone(),
        due,
        due_iso: due.map(iso_day).unwrap_or_default(),
        fixed,
        offset_days: milestone.offset_days,
        owner_name,
        previous_owner_name: String::new(),
        dependency_id: milestone.dependency_id.clone(),
        dependency_label: String::new(),
        completed,
        completed_owner_name: milestone.completed_owner_name.clone(),
        evidence_label: milestone.evidence_label.clone(),
        evidence_tab: milestone.evidence_tab.clone(),
        source_unavailable: milestone.source_unavailable,
        status: String::new(),
        proposed_due_iso: None,
    };
    entry.status = status_of(&entry, today, None);
    entry
}

pub fn build_timeline(
    employees: &[Value],
    milestones: &[Value],
    today: &str,
    holidays: &[i64],
) -> Vec<Entry> {
    let today_day = date_to_days(today).unwrap_or(0);
    let holiday_days: Vec<i32> = holidays.iter().map(|day| *day as i32).collect();
    let employees = normalize_employees(employees);
    let all = normalize_milestones(milestones);
    let mut entries = Vec::new();
    for employee in &employees {
        let mut own: Vec<Milestone> = all
            .iter()
            .filter(|ms| ms.shared && ms.employee_id == employee.id)
            .cloned()
            .collect();
        if own.is_empty() {
            own = derive_milestones(employee);
        }
        for milestone in &own {
            entries.push(make_entry(milestone, employee, today_day, &holiday_days));
        }
    }
    let snapshot = entries.clone();
    for entry in &mut entries {
        if entry.dependency_id.is_empty() {
            continue;
        }
        if let Some(dependency) = snapshot.iter().find(|row| row.id == entry.dependency_id) {
            entry.dependency_label = dependency.label.clone();
            entry.status = status_of(entry, today_day, Some(dependency.completed));
        }
    }
    entries.sort_by(|left, right| {
        left.due_iso
            .cmp(&right.due_iso)
            .then_with(|| left.label.cmp(&right.label))
    });
    entries
}

pub fn propose_reschedule(
    entries: &[Entry],
    start_date: &str,
    today: &str,
    holidays: &[i64],
) -> Vec<Entry> {
    let today_day = date_to_days(today).unwrap_or(0);
    let holiday_days: Vec<i32> = holidays.iter().map(|day| *day as i32).collect();
    let start = date_to_days(start_date);
    entries
        .iter()
        .map(|entry| {
            let mut next = entry.clone();
            if entry.completed || entry.fixed {
                return next;
            }
            let Some(start_day) = start else {
                return next;
            };
            let Some(offset) = entry.offset_days else {
                return next;
            };
            if let Some(due) = entry.due {
                if due - today_day <= 0 {
                    return next;
                }
            }
            let proposed = next_working_day(add_days(start_day, offset as i32), &holiday_days);
            if proposed - today_day < 0 {
                return next;
            }
            let proposed_iso = iso_day(proposed);
            if entry.due.is_some() && proposed_iso == entry.due_iso {
                return next;
            }
            next.proposed_due_iso = Some(proposed_iso.clone());
            next.due = Some(proposed);
            next.due_iso = proposed_iso;
            next.status = status_of(&next, today_day, None);
            next
        })
        .collect()
}

pub fn apply_handover(entries: &[Entry], next_owner: &str) -> Vec<Entry> {
    let owner = next_owner.trim();
    if owner.is_empty() {
        return entries.to_vec();
    }
    entries
        .iter()
        .map(|entry| {
            if entry.completed {
                return entry.clone();
            }
            let mut next = entry.clone();
            next.previous_owner_name = if entry.owner_name.is_empty() {
                entry.previous_owner_name.clone()
            } else {
                entry.owner_name.clone()
            };
            next.owner_name = owner.to_string();
            next
        })
        .collect()
}

pub fn next_checkin(entries: &[Entry], today: &str) -> Option<Entry> {
    let today_day = date_to_days(today).unwrap_or(0);
    let mut candidates: Vec<Entry> = entries
        .iter()
        .filter(|entry| {
            if entry.completed || entry.due.is_none() || entry.owner_name.is_empty() {
                return false;
            }
            matches!(entry.kind.as_str(), "checkin" | "review" | "appointment")
                && entry.due.unwrap_or(today_day) - today_day >= 0
        })
        .cloned()
        .collect();
    candidates.sort_by(|left, right| {
        left.due_iso
            .cmp(&right.due_iso)
            .then_with(|| left.label.cmp(&right.label))
    });
    candidates.into_iter().next()
}
