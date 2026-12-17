const METRIC_PRIVATE: &str = "m-private";

pub fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = year - (if month <= 2 { 1 } else { 0 });
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400;
    let adjusted = month + (if month > 2 { -3 } else { 9 });
    let doy = (153 * adjusted + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719468;
    let era = (if z >= 0 { z } else { z - 146096 }) / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + (if mp < 10 { 3 } else { -9 });
    (y + (if m <= 2 { 1 } else { 0 }), m, d)
}

pub fn parse_date(value: &str) -> Option<i64> {
    let bytes = value.as_bytes();
    if bytes.len() < 10 {
        return None;
    }
    let year = value.get(0..4)?.parse::<i64>().ok()?;
    let month = value.get(5..7)?.parse::<i64>().ok()?;
    let day = value.get(8..10)?.parse::<i64>().ok()?;
    Some(days_from_civil(year, month, day))
}

pub fn iso_date(days: i64) -> String {
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

pub fn add_days(days: i64, offset: i64) -> i64 {
    days + offset
}

pub fn is_working_day(days: i64, holidays: &[String]) -> bool {
    let weekday = (days + 3).rem_euclid(7);
    if weekday >= 5 {
        return false;
    }
    !holidays.iter().any(|holiday| holiday == &iso_date(days))
}

pub fn next_working_day(mut days: i64, holidays: &[String]) -> i64 {
    let mut guard = 0;
    while !is_working_day(days, holidays) && guard < 30 {
        days += 1;
        guard += 1;
    }
    days
}

#[derive(Clone, Debug)]
struct Milestone {
    pub id: &'static str,
    pub employee_id: &'static str,
    pub kind: &'static str,
    pub label: &'static str,
    pub offset_days: Option<i64>,
    pub fixed_date: Option<&'static str>,
    pub visibility: &'static str,
    pub owner_name: &'static str,
    pub dependency_id: &'static str,
    pub completed: bool,
    pub completed_owner_name: &'static str,
    pub evidence_label: &'static str,
    pub evidence_tab: &'static str,
    pub source_unavailable: bool,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub id: &'static str,
    pub kind: &'static str,
    pub label: &'static str,
    pub employee_id: &'static str,
    pub department: &'static str,
    pub due: i64,
    pub due_iso: String,
    pub fixed: bool,
    pub offset_days: Option<i64>,
    pub owner_name: String,
    pub previous_owner_name: String,
    pub dependency_id: &'static str,
    pub dependency_label: String,
    pub completed: bool,
    pub completed_owner_name: String,
    pub evidence_label: &'static str,
    pub evidence_tab: &'static str,
    pub source_unavailable: bool,
    pub status: String,
    pub proposed_due_iso: Option<String>,
}

pub fn status_of(
    completed: bool,
    source_unavailable: bool,
    dependency_id: &str,
    dependency_completed: Option<bool>,
    owner_name: &str,
    due: i64,
    today: i64,
) -> String {
    if completed {
        return "completed".to_string();
    }
    if source_unavailable {
        return "source_unavailable".to_string();
    }
    if !dependency_id.is_empty() && dependency_completed == Some(false) {
        return "waiting".to_string();
    }
    let diff = due - today;
    if diff < 0 {
        return "overdue".to_string();
    }
    if diff <= 7 {
        return "due_soon".to_string();
    }
    if owner_name.is_empty() {
        return "unassigned".to_string();
    }
    "upcoming".to_string()
}

pub fn build_timeline(today: &str, holidays: &[String]) -> Vec<Entry> {
    let today_days = parse_date(today).unwrap_or(0);
    let employees = [
        ("e1", "2026-07-01", "engineering"),
        ("e2", "2026-06-01", "sales"),
    ];
    let milestones = vec![
        Milestone {
            id: "m-week",
            employee_id: "e1",
            kind: "checkin",
            label: "First week check-in",
            offset_days: Some(7),
            fixed_date: None,
            visibility: "shared",
            owner_name: "Ana Manager",
            dependency_id: "",
            completed: true,
            completed_owner_name: "Ana Manager",
            evidence_label: "Onboarding 101",
            evidence_tab: "training",
            source_unavailable: false,
        },
        Milestone {
            id: "m-30",
            employee_id: "e1",
            kind: "checkin",
            label: "30-day check-in",
            offset_days: Some(30),
            fixed_date: None,
            visibility: "shared",
            owner_name: "",
            dependency_id: "",
            completed: false,
            completed_owner_name: "",
            evidence_label: "",
            evidence_tab: "",
            source_unavailable: false,
        },
        Milestone {
            id: "m-90",
            employee_id: "e1",
            kind: "checkin",
            label: "90-day review",
            offset_days: Some(90),
            fixed_date: None,
            visibility: "shared",
            owner_name: "Ana Manager",
            dependency_id: "m-30",
            completed: false,
            completed_owner_name: "",
            evidence_label: "",
            evidence_tab: "",
            source_unavailable: false,
        },
        Milestone {
            id: "m-review",
            employee_id: "e1",
            kind: "appointment",
            label: "First review",
            offset_days: None,
            fixed_date: Some("2026-08-20"),
            visibility: "shared",
            owner_name: "Ana Manager",
            dependency_id: "",
            completed: false,
            completed_owner_name: "",
            evidence_label: "",
            evidence_tab: "",
            source_unavailable: false,
        },
        Milestone {
            id: METRIC_PRIVATE,
            employee_id: "e1",
            kind: "checkin",
            label: "Private remark",
            offset_days: Some(10),
            fixed_date: None,
            visibility: "private",
            owner_name: "",
            dependency_id: "",
            completed: false,
            completed_owner_name: "",
            evidence_label: "",
            evidence_tab: "",
            source_unavailable: false,
        },
        Milestone {
            id: "m-recruit",
            employee_id: "e1",
            kind: "recruiting",
            label: "Recruiting history",
            offset_days: Some(5),
            fixed_date: None,
            visibility: "shared",
            owner_name: "",
            dependency_id: "",
            completed: false,
            completed_owner_name: "",
            evidence_label: "",
            evidence_tab: "",
            source_unavailable: false,
        },
        Milestone {
            id: "m-src",
            employee_id: "e2",
            kind: "training",
            label: "Policy course",
            offset_days: Some(30),
            fixed_date: None,
            visibility: "shared",
            owner_name: "Ana Manager",
            dependency_id: "",
            completed: true,
            completed_owner_name: "",
            evidence_label: "Policy course",
            evidence_tab: "training",
            source_unavailable: true,
        },
    ];
    let mut entries: Vec<Entry> = Vec::new();
    for (employee_id, start_text, department) in employees {
        let start = parse_date(start_text).unwrap_or(0);
        for milestone in &milestones {
            if milestone.employee_id != employee_id {
                continue;
            }
            if milestone.visibility == "private" || milestone.kind == "recruiting" {
                continue;
            }
            let resolved = if let Some(fixed) = milestone.fixed_date {
                Some((parse_date(fixed).unwrap_or(0), true))
            } else if let Some(offset) = milestone.offset_days {
                Some((
                    next_working_day(add_days(start, offset), holidays),
                    false,
                ))
            } else {
                None
            };
            let due = match resolved {
                Some((value, _)) => value,
                None => continue,
            };
            let fixed = matches!(resolved, Some((_, true)));
            let completed = milestone.completed && !milestone.source_unavailable;
            let owner_name = if completed {
                if milestone.completed_owner_name.is_empty() {
                    milestone.owner_name.to_string()
                } else {
                    milestone.completed_owner_name.to_string()
                }
            } else {
                milestone.owner_name.to_string()
            };
            let status = status_of(
                completed,
                milestone.source_unavailable,
                milestone.dependency_id,
                None,
                &owner_name,
                due,
                today_days,
            );
            entries.push(Entry {
                id: milestone.id,
                kind: milestone.kind,
                label: milestone.label,
                employee_id,
                department,
                due,
                due_iso: iso_date(due),
                fixed,
                offset_days: milestone.offset_days,
                owner_name,
                previous_owner_name: String::new(),
                dependency_id: milestone.dependency_id,
                dependency_label: String::new(),
                completed,
                completed_owner_name: milestone.completed_owner_name.to_string(),
                evidence_label: milestone.evidence_label,
                evidence_tab: milestone.evidence_tab,
                source_unavailable: milestone.source_unavailable,
                status,
                proposed_due_iso: None,
            });
        }
    }
    let dependency_status: Vec<(String, String, bool)> = entries
        .iter()
        .map(|entry| {
            (
                entry.dependency_id.to_string(),
                entry.label.to_string(),
                entry.completed,
            )
        })
        .collect();
    for entry in &mut entries {
        if entry.dependency_id.is_empty() {
            continue;
        }
        if let Some((_, label, completed)) = dependency_status
            .iter()
            .find(|(id, _, _)| id == entry.dependency_id)
        {
            entry.dependency_label = label.clone();
            entry.status = status_of(
                entry.completed,
                entry.source_unavailable,
                entry.dependency_id,
                Some(*completed),
                &entry.owner_name,
                entry.due,
                today_days,
            );
        }
    }
    entries.sort_by(|left, right| {
        left.due_iso
            .cmp(&right.due_iso)
            .then_with(|| left.label.cmp(right.label))
    });
    entries
}

pub fn propose_reschedule(entries: &[Entry], start_date: &str, today: &str, holidays: &[String]) -> Vec<Entry> {
    let start = parse_date(start_date).unwrap_or(0);
    let today_days = parse_date(today).unwrap_or(0);
    entries
        .iter()
        .map(|entry| {
            let mut moved = entry.clone();
            if entry.completed || entry.fixed {
                return moved;
            }
            let offset = match entry.offset_days {
                Some(value) => value,
                None => return moved,
            };
            if entry.due - today_days <= 0 {
                return moved;
            }
            let proposed = next_working_day(add_days(start, offset), holidays);
            if proposed - today_days < 0 || proposed == entry.due {
                return moved;
            }
            moved.proposed_due_iso = Some(iso_date(proposed));
            moved.status = status_of(
                entry.completed,
                entry.source_unavailable,
                entry.dependency_id,
                None,
                &entry.owner_name,
                proposed,
                today_days,
            );
            moved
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
            let mut handed = entry.clone();
            if entry.completed {
                return handed;
            }
            handed.previous_owner_name = if entry.owner_name.is_empty() {
                entry.previous_owner_name.clone()
            } else {
                entry.owner_name.clone()
            };
            handed.owner_name = owner.to_string();
            handed
        })
        .collect()
}

pub fn next_checkin<'a>(entries: &'a [Entry], today: &str) -> Option<&'a Entry> {
    let today_days = parse_date(today).unwrap_or(0);
    entries
        .iter()
        .filter(|entry| {
            if entry.completed || entry.owner_name.is_empty() {
                return false;
            }
            if !matches!(entry.kind, "checkin" | "review" | "appointment") {
                return false;
            }
            entry.due - today_days >= 0
        })
        .min_by(|left, right| left.due.cmp(&right.due))
}

pub fn entry_by_id<'a>(entries: &'a [Entry], id: &str) -> Option<&'a Entry> {
    entries.iter().find(|entry| entry.id == id)
}
