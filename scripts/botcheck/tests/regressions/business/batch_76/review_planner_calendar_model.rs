use super::support::{require_locale_key, require_match, require_text, read, suite};
use std::collections::{BTreeMap, BTreeSet};

const TODAY: &str = "2026-02-01";
const HORIZON_DAYS: i64 = 30;
const REVIEW_KEYS: &[&str] = &[
    "vault-review-open", "vault-review-title", "vault-review-hint", "vault-review-group",
    "vault-review-group-owner", "vault-review-group-week", "vault-review-workspace",
    "vault-review-workspace-default",
    "vault-review-section-overdue", "vault-review-section-upcoming",
    "vault-review-section-unassigned", "vault-review-section-unscheduled",
    "vault-review-section-completed", "vault-review-owner", "vault-review-owner-unassigned",
    "vault-review-week", "vault-review-undated", "vault-review-due", "vault-review-expiry",
    "vault-review-no-expiry", "vault-review-unscheduled-date", "vault-review-complete",
    "vault-review-complete-label", "vault-review-completed-badge", "vault-review-date",
    "vault-review-date-label", "vault-review-preview", "vault-review-reschedule", "vault-review-reschedule-label",
    "vault-review-completed", "vault-review-rescheduled", "vault-review-date-required",
    "vault-review-save-error", "vault-review-retry", "vault-review-empty",
    "vault-review-history", "vault-review-history-completed", "vault-review-history-rescheduled",
];

#[derive(Clone, Debug)]
struct Item {
    id: String,
    name: String,
    owner: String,
    status: String,
    expires_at: Option<String>,
    workspace: String,
    review_due: Option<String>,
    review_cycle: String,
    protected_note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct HistoryEntry {
    action: String,
    from: Option<String>,
    due_date: Option<String>,
}

#[derive(Clone, Debug)]
struct PlanItem {
    key: String,
    due_date: String,
    status: String,
    history: Vec<HistoryEntry>,
}

#[derive(Clone, Debug)]
struct Row {
    key: String,
    workspace: String,
    record_id: String,
    cycle_id: String,
    label: String,
    owner: String,
    due_date: String,
    expiry: String,
    status: String,
    history: Vec<HistoryEntry>,
    protected_note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum PendingAction {
    Complete,
    Reschedule(String),
}

#[derive(Clone, Debug)]
struct ReviewView {
    open: bool,
    workspace: String,
    group_by: String,
    by_workspace: BTreeMap<String, String>,
}

struct ReviewModel {
    items: Vec<Item>,
    saved: BTreeMap<String, PlanItem>,
    view: ReviewView,
    storage_fail_once: bool,
    pending: Option<(String, PendingAction)>,
    error: String,
    error_hidden: bool,
    retry_hidden: bool,
    status: String,
    panel_hidden: bool,
    expanded: bool,
    search: String,
}

fn parse_day(value: &str) -> Option<(i32, u32, u32)> {
    let bytes = value.as_bytes();
    if bytes.len() < 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let year = match value[0..4].parse::<i32>() {
        Ok(parsed) => parsed,
        Err(_) => return None,
    };
    let month = match value[5..7].parse::<u32>() {
        Ok(parsed) => parsed,
        Err(_) => return None,
    };
    let day = match value[8..10].parse::<u32>() {
        Ok(parsed) => parsed,
        Err(_) => return None,
    };
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some((year, month, day))
}

fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year } as i64;
    let m = month as i64;
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn day_number(value: &str) -> Option<i64> {
    let (year, month, day) = parse_day(value)?;
    Some(days_from_civil(year, month, day))
}

fn format_day(value: &str) -> String {
    match parse_day(value) {
        Some(_) => value.to_string(),
        None => value.to_string(),
    }
}

fn week_start(value: &str) -> String {
    let day = match day_number(value) {
        Some(day) => day,
        None => return String::new(),
    };
    let weekday = (day + 4).rem_euclid(7);
    let monday = day - ((weekday + 6) % 7);
    let (year, month, day_of_month) = civil_from_days(monday);
    format!("{year:04}-{month:02}-{day_of_month:02}")
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year as i32, m as u32, d as u32)
}

impl ReviewModel {
    fn fixture() -> Self {
        let item = |id: &str, name: &str, owner: &str, status: &str, expires: Option<&str>,
                    workspace: &str, due: Option<&str>, cycle: &str| Item {
            id: id.to_string(),
            name: name.to_string(),
            owner: owner.to_string(),
            status: status.to_string(),
            expires_at: expires.map(str::to_string),
            workspace: workspace.to_string(),
            review_due: due.map(str::to_string),
            review_cycle: cycle.to_string(),
            protected_note: None,
        };
        let mut protected = item(
            "rec-protected", "Protected prod credential", "ana", "active",
            Some("2026-04-16T12:00:00.000Z"), "beta", Some("2026-02-13"), "2026-Q1",
        );
        protected.protected_note = Some("DO-NOT-RENDER root-do-not-render https://secret.example".to_string());
        Self {
            items: vec![
                item("rec-overdue", "Northwind archive key", "ana", "active",
                     Some("2026-08-20T12:00:00.000Z"), "alpha", Some("2026-01-27"), "2026-Q1"),
                item("rec-ten", "Contoso deploy token", "bo", "active",
                     Some("2026-06-01T12:00:00.000Z"), "alpha", Some("2026-02-11"), "2026-Q1"),
                item("rec-25", "Fabrikam mail relay", "cy", "active",
                     Some("2026-05-02T12:00:00.000Z"), "alpha", Some("2026-02-26"), "2026-Q1"),
                item("rec-unassigned", "Tailspin partner portal", "", "active",
                     Some("2026-04-02T12:00:00.000Z"), "alpha", Some("2026-02-04"), "2026-Q1"),
                item("rec-no-date", "Adventure document seal", "ana", "active",
                     None, "alpha", None, "current"),
                item("rec-archived", "Legacy archive 2019", "ana", "archived",
                     Some("2026-03-03T12:00:00.000Z"), "alpha", Some("2026-01-02"), "2025-Q4"),
                item("rec-beta", "Beta payments gateway", "dee", "active",
                     Some("2026-07-01T12:00:00.000Z"), "beta", Some("2026-02-11"), "2026-Q1"),
                protected,
            ],
            saved: BTreeMap::new(),
            view: ReviewView {
                open: false,
                workspace: String::new(),
                group_by: "owner".to_string(),
                by_workspace: BTreeMap::new(),
            },
            storage_fail_once: false,
            pending: None,
            error: String::new(),
            error_hidden: true,
            retry_hidden: true,
            status: String::new(),
            panel_hidden: true,
            expanded: false,
            search: String::new(),
        }
    }

    fn local_day_components(year: i32, month: u32, day: u32) -> String {
        format!("{year:04}-{month:02}-{day:02}")
    }

    fn key_of(workspace: &str, record_id: &str, cycle: &str) -> String {
        format!("{workspace}/{record_id}/{cycle}")
    }

    fn bucket(&self, due_date: &str, owner: &str, status: &str, today: &str) -> String {
        if status == "completed" {
            return "completed".to_string();
        }
        if due_date.is_empty() {
            return "unscheduled".to_string();
        }
        if owner.is_empty() {
            return "unassigned".to_string();
        }
        let today_num = match day_number(today) {
            Some(value) => value,
            None => return "unscheduled".to_string(),
        };
        let due_num = match day_number(due_date) {
            Some(value) => value,
            None => return "unscheduled".to_string(),
        };
        let diff = due_num - today_num;
        if diff < 0 {
            "overdue".to_string()
        } else if diff <= HORIZON_DAYS {
            "upcoming".to_string()
        } else {
            "later".to_string()
        }
    }

    fn seeded_due(&self, item: &Item) -> String {
        if let Some(due) = &item.review_due {
            if parse_day(due).is_some() {
                return due.clone();
            }
        }
        match &item.expires_at {
            Some(expiry) => {
                if expiry.len() >= 10 && parse_day(&expiry[..10]).is_some() {
                    expiry[..10].to_string()
                } else {
                    String::new()
                }
            }
            None => String::new(),
        }
    }

    fn rows(&self, today: &str) -> Vec<Row> {
        let mut seen = BTreeSet::new();
        let mut rows = Vec::new();
        for item in &self.items {
            if item.id.is_empty() || item.status == "archived" {
                continue;
            }
            let cycle = if item.review_cycle.is_empty() { "current" } else { &item.review_cycle };
            let key = Self::key_of(&item.workspace, &item.id, cycle);
            if !seen.insert(key.clone()) {
                continue;
            }
            let plan = self.saved.get(&key);
            let due_date = match plan {
                Some(value) if !value.due_date.is_empty() => value.due_date.clone(),
                _ => self.seeded_due(item),
            };
            let owner = if !item.owner.is_empty() {
                item.owner.clone()
            } else {
                match plan {
                    Some(_) => String::new(),
                    None => String::new(),
                }
            };
            let status = match plan {
                Some(value) if value.status == "completed" => "completed".to_string(),
                _ => "open".to_string(),
            };
            rows.push(Row {
                key,
                workspace: item.workspace.clone(),
                record_id: item.id.clone(),
                cycle_id: cycle.to_string(),
                label: item.name.clone(),
                owner,
                due_date,
                expiry: match &item.expires_at {
                    Some(value) => value.clone(),
                    None => String::new(),
                },
                status,
                history: match plan {
                    Some(value) => value.history.clone(),
                    None => Vec::new(),
                },
                protected_note: item.protected_note.clone(),
            });
        }
        rows
    }

    fn workspaces(rows: &[Row]) -> Vec<String> {
        let mut set = BTreeSet::new();
        for row in rows {
            set.insert(row.workspace.clone());
        }
        if set.is_empty() {
            return vec!["default".to_string()];
        }
        set.into_iter().collect()
    }

    fn toggle_open(&mut self) {
        self.view.open = !self.view.open;
        self.panel_hidden = !self.view.open;
        self.expanded = self.view.open;
        if self.view.open {
            let rows = self.rows(TODAY);
            let workspaces = Self::workspaces(&rows);
            if self.view.workspace.is_empty() || !workspaces.contains(&self.view.workspace) {
                self.view.workspace = workspaces[0].clone();
            }
            self.status = "Upcoming reviews".to_string();
        }
    }

    fn select_workspace(&mut self, next: &str) {
        self.view
            .by_workspace
            .insert(self.view.workspace.clone(), self.view.group_by.clone());
        self.view.workspace = next.to_string();
        self.view.group_by = match self.view.by_workspace.get(next) {
            Some(value) => value.clone(),
            None => "owner".to_string(),
        };
    }

    fn set_group(&mut self, group: &str) {
        self.view.group_by = if group == "week" {
            "week".to_string()
        } else {
            "owner".to_string()
        };
        self.view
            .by_workspace
            .insert(self.view.workspace.clone(), self.view.group_by.clone());
    }

    fn bucket_counts(&self, workspace: &str) -> BTreeMap<String, usize> {
        let mut counts = BTreeMap::new();
        for key in ["overdue", "upcoming", "unassigned", "unscheduled", "completed"] {
            counts.insert(key.to_string(), 0usize);
        }
        for row in self.rows(TODAY) {
            if row.workspace != workspace {
                continue;
            }
            let bucket = self.bucket(&row.due_date, &row.owner, &row.status, TODAY);
            if let Some(count) = counts.get_mut(&bucket) {
                *count += 1;
            }
        }
        counts
    }

    fn rows_in_bucket(&self, workspace: &str, kind: &str) -> Vec<Row> {
        self.rows(TODAY)
            .into_iter()
            .filter(|row| {
                row.workspace == workspace
                    && self.bucket(&row.due_date, &row.owner, &row.status, TODAY) == kind
            })
            .collect()
    }

    fn row_by_key(&self, key: &str) -> Option<Row> {
        self.rows(TODAY).into_iter().find(|row| row.key == key)
    }
}

#[path = "review_planner_catalog_markup_and_layout.rs"]
mod review_planner_catalog_markup_and_layout;
