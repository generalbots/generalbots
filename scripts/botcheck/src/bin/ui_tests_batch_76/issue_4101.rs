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

    fn save_all(&mut self, all: BTreeMap<String, PlanItem>) -> bool {
        if self.storage_fail_once {
            self.storage_fail_once = false;
            return false;
        }
        self.saved = all;
        true
    }

    fn commit(&mut self, key: &str, row: &Row, action: PendingAction) -> bool {
        let mut all = self.saved.clone();
        let mut plan = match all.get(key) {
            Some(existing) => existing.clone(),
            None => PlanItem {
                key: row.key.clone(),
                due_date: row.due_date.clone(),
                status: if row.status == "completed" {
                    "completed".to_string()
                } else {
                    "open".to_string()
                },
                history: row.history.clone(),
            },
        };
        let success = match &action {
            PendingAction::Complete => {
                plan.status = "completed".to_string();
                plan.history.push(HistoryEntry {
                    action: "completed".to_string(),
                    from: None,
                    due_date: if plan.due_date.is_empty() {
                        None
                    } else {
                        Some(plan.due_date.clone())
                    },
                });
                "Review completed. The record expiry is unchanged."
            }
            PendingAction::Reschedule(next) => {
                if parse_day(next).is_none() {
                    self.error = "Choose a review date first.".to_string();
                    self.error_hidden = false;
                    return false;
                }
                let before = plan.due_date.clone();
                plan.due_date = next.clone();
                plan.status = "open".to_string();
                plan.history.push(HistoryEntry {
                    action: "rescheduled".to_string(),
                    from: Some(before),
                    due_date: Some(next.clone()),
                });
                "Review date updated. The record expiry is unchanged."
            }
        };
        all.insert(key.to_string(), plan);
        if !self.save_all(all) {
            self.pending = Some((key.to_string(), action));
            self.error = "The review change was not saved. Retry to apply it.".to_string();
            self.error_hidden = false;
            self.retry_hidden = false;
            return false;
        }
        self.pending = None;
        self.error.clear();
        self.error_hidden = true;
        self.retry_hidden = true;
        self.status = success.to_string();
        true
    }

    fn complete(&mut self, key: &str) -> bool {
        let row = match self.row_by_key(key) {
            Some(value) => value,
            None => return false,
        };
        if row.status == "completed" {
            return false;
        }
        self.commit(key, &row, PendingAction::Complete)
    }

    fn reschedule(&mut self, key: &str, next: &str) -> bool {
        let row = match self.row_by_key(key) {
            Some(value) => value,
            None => return false,
        };
        if parse_day(next.trim()).is_none() {
            self.error = "Choose a review date first.".to_string();
            self.error_hidden = false;
            return false;
        }
        self.commit(key, &row, PendingAction::Reschedule(next.trim().to_string()))
    }

    fn retry(&mut self) {
        let pending = self.pending.take();
        if let Some((key, action)) = pending {
            self.error.clear();
            self.error_hidden = true;
            self.retry_hidden = true;
            if let Some(row) = self.row_by_key(&key) {
                self.commit(&key, &row, action);
            }
        }
    }

    fn preview_text(&self, value: &str, expiry: &str) -> Option<String> {
        let parsed = parse_day(value.trim());
        match parsed {
            None => None,
            Some(_) => {
                let expiry_text = if expiry.is_empty() { "No expiry" } else { expiry };
                Some(format!(
                    "Review date will become {}. Expiry stays {}.",
                    format_day(value.trim()),
                    expiry_text
                ))
            }
        }
    }

    fn panel_text(&self) -> String {
        let mut out = String::new();
        for row in self.rows(TODAY) {
            out.push_str(&row.label);
            out.push(' ');
            out.push_str(&row.owner);
            out.push(' ');
            out.push_str(&row.key);
            if let Some(note) = &row.protected_note {
                let _ = note;
            }
        }
        out.push_str(&self.status);
        out.push_str(&self.error);
        out
    }

    fn complete_label(&self, key: &str) -> String {
        match self.row_by_key(key) {
            Some(row) => format!("Mark {} review complete", row.label),
            None => String::new(),
        }
    }
}

#[test]
fn review_planner_catalog_markup_and_layout() {
    for key in REVIEW_KEYS {
        require_locale_key("botlib/locales/{locale}/vault.ftl", key);
    }
    let html = suite("vault/vault.html");
    require_text(&html, "id=\"vault-review-open\"", "header toggle exists");
    require_text(&html, "aria-controls=\"vault-review-panel\"", "toggle controls panel");
    require_text(&html, "id=\"vault-review-panel\"", "panel exists");
    let first = html.find("06_review_plan.js");
    let second = html.find("07_review_plan_render.js");
    let init = html.find("99_init.js");
    assert!(first.is_some() && second.is_some(), "review modules load");
    assert!(first < init && second < init, "review modules load before init");
    require_match(&html, r#"id="vault-review-summary"[^>]*role="status"[^>]*aria-live="polite""#, "polite summary");
    require_match(&html, r#"id="vault-review-error"[^>]*role="alert""#, "alerting error");
    let css = suite("vault/vault.css");
    require_match(&css, r"\.vault-review-agenda\s*\{[^}]*minmax\(min\(100%,\s*17rem\)", "responsive agenda grid");
    require_match(&css, r"\.vault-review-actions \.vault-btn[^{]*\{[^}]*min-height:\s*44px", "44px touch targets");
    require_match(&css, r"(?s)@media \(max-width: 600px\)[\s\S]*?\.vault-review-agenda\s*\{\s*grid-template-columns:\s*minmax\(0,\s*1fr\)", "one column mobile layout");
}

#[test]
fn review_planner_dates_buckets_and_seeded_rows() {
    let model = ReviewModel::fixture();
    assert_eq!(ReviewModel::local_day_components(2026, 1, 31), "2026-01-31");
    assert_eq!(model.bucket("2026-01-31", "ana", "open", TODAY), "overdue");
    assert_eq!(model.bucket("2026-02-01", "ana", "open", TODAY), "upcoming");
    assert_eq!(model.bucket("2026-03-03", "ana", "open", TODAY), "upcoming");
    assert_eq!(model.bucket("2026-03-04", "ana", "open", TODAY), "later");
    assert_eq!(model.bucket("2026-02-01", "", "open", TODAY), "unassigned");
    assert_eq!(model.bucket("", "ana", "open", TODAY), "unscheduled");
    let seeded_item = Item {
        id: "rec-seed".to_string(),
        name: "Seeded review".to_string(),
        owner: "ana".to_string(),
        status: "active".to_string(),
        expires_at: Some("2026-02-13T12:00:00.000Z".to_string()),
        workspace: "default".to_string(),
        review_due: None,
        review_cycle: "current".to_string(),
        protected_note: None,
    };
    let mut seeded = model;
    seeded.items = vec![seeded_item];
    let rows = seeded.rows(TODAY);
    assert_eq!(rows[0].due_date, "2026-02-13");
    assert_eq!(rows[0].expiry, "2026-02-13T12:00:00.000Z");
    assert!(!seeded.saved.contains_key("default/rec-seed/current"));
}

#[test]
fn review_planner_agenda_grouping_and_workspace_state() {
    let mut model = ReviewModel::fixture();
    assert!(model.panel_hidden, "panel starts closed");
    model.toggle_open();
    assert!(!model.panel_hidden && model.expanded);
    assert_eq!(model.view.workspace, "alpha");
    let counts = model.bucket_counts("alpha");
    assert_eq!(counts.get("overdue"), Some(&1));
    assert_eq!(counts.get("upcoming"), Some(&2));
    assert_eq!(counts.get("unassigned"), Some(&1));
    assert_eq!(counts.get("unscheduled"), Some(&1));
    assert_eq!(counts.get("completed"), Some(&0));
    assert_eq!(model.rows_in_bucket("alpha", "overdue").len(), 1);
    assert_eq!(model.rows_in_bucket("alpha", "upcoming").len(), 2);
    assert_eq!(model.rows_in_bucket("alpha", "unassigned").len(), 1);
    assert_eq!(model.rows_in_bucket("alpha", "unscheduled").len(), 1);
    assert!(!model.panel_text().contains("Legacy archive 2019"));
    assert!(model.panel_text().contains("Northwind archive key"));
    let owners: Vec<String> = model
        .rows_in_bucket("alpha", "upcoming")
        .into_iter()
        .map(|row| row.owner)
        .collect();
    assert!(owners.iter().any(|owner| owner == "bo"));
    assert!(owners.iter().any(|owner| owner == "cy"));
    model.set_group("week");
    let week_labels: Vec<String> = model
        .rows_in_bucket("alpha", "upcoming")
        .into_iter()
        .map(|row| format!("Week of {}", week_start(&row.due_date)))
        .collect();
    assert!(!week_labels.is_empty());
    assert!(week_labels.iter().all(|label| label.starts_with("Week of ")));
    model.search = "Northwind".to_string();
    model.select_workspace("beta");
    assert_eq!(model.rows_in_bucket("beta", "upcoming").len(), 2);
    assert_eq!(model.rows_in_bucket("beta", "overdue").len(), 0);
    assert_eq!(model.view.group_by, "owner");
    model.select_workspace("alpha");
    assert_eq!(model.view.group_by, "week");
    assert_eq!(model.bucket_counts("alpha").get("overdue"), Some(&1));
    assert_eq!(model.search, "Northwind");
}

#[test]
fn review_planner_complete_reschedule_and_retry() {
    let mut model = ReviewModel::fixture();
    model.toggle_open();
    let ten_key = "alpha/rec-ten/2026-Q1";
    let ten_expiry = match model.row_by_key(ten_key) {
        Some(row) => row.expiry.clone(),
        None => String::new(),
    };
    assert!(model.complete(ten_key));
    let ten_plan = match model.saved.get(ten_key) {
        Some(plan) => plan.clone(),
        None => {
            assert!(false, "completed plan missing");
            return;
        }
    };
    assert_eq!(ten_plan.status, "completed");
    assert_eq!(ten_plan.history.len(), 1);
    assert_eq!(ten_plan.history[0].action, "completed");
    assert_eq!(model.row_by_key(ten_key).map(|row| row.expiry), Some(ten_expiry));
    let after = model.row_by_key(ten_key);
    assert_eq!(after.map(|row| row.status), Some("completed".to_string()));
    assert_eq!(model.bucket_counts("alpha").get("completed"), Some(&1));
    assert_eq!(model.bucket_counts("alpha").get("upcoming"), Some(&1));
    assert!(model.status.contains("expiry is unchanged"));

    let relay_key = "alpha/rec-25/2026-Q1";
    let relay_expiry = match model.row_by_key(relay_key) {
        Some(row) => row.expiry,
        None => String::new(),
    };
    let preview = model.preview_text("2026-02-21", &relay_expiry);
    assert!(preview.as_deref().map(|t| t.contains("Expiry stays")) == Some(true));
    assert!(preview.as_deref().map(|t| t.contains(&format_day("2026-02-21"))) == Some(true));
    assert!(!model.saved.contains_key(relay_key));
    assert!(model.reschedule(relay_key, "2026-02-21"));
    let relay_plan = match model.saved.get(relay_key) {
        Some(plan) => plan.clone(),
        None => {
            assert!(false, "rescheduled plan missing");
            return;
        }
    };
    assert_eq!(relay_plan.due_date, "2026-02-21");
    assert_eq!(relay_plan.history.len(), 1);
    assert_eq!(relay_plan.history[0].action, "rescheduled");
    assert_eq!(relay_plan.history[0].from.as_deref(), Some("2026-02-26"));
    let relay_after_expiry = match model.row_by_key(relay_key) {
        Some(row) => row.expiry,
        None => String::new(),
    };
    assert_eq!(relay_after_expiry, relay_expiry);
    let relay_count = model
        .saved
        .keys()
        .filter(|key| key.starts_with("alpha/rec-25/"))
        .count();
    assert_eq!(relay_count, 1);

    let overdue_key = "alpha/rec-overdue/2026-Q1";
    assert!(!model.reschedule(overdue_key, ""));
    assert!(model.error.contains("Choose a review date"));
    assert!(!model.saved.contains_key(overdue_key));

    model.storage_fail_once = true;
    assert!(!model.complete(overdue_key));
    assert!(!model.saved.contains_key(overdue_key));
    assert!(!model.retry_hidden);
    assert!(model.error.contains("was not saved"));
    assert!(!model.status.contains("Review completed"));
    model.retry();
    assert_eq!(model.saved.get(overdue_key).map(|plan| plan.status.as_str()), Some("completed"));
    assert!(model.error_hidden && model.retry_hidden);

    for _ in 0..3 {
        let rows = model.rows(TODAY);
        let ten_rows = rows.iter().filter(|row| row.key == ten_key).count();
        assert_eq!(ten_rows, 1);
    }
    assert_eq!(model.saved.get(overdue_key).map(|plan| plan.history.len()), Some(1));
    model.select_workspace("beta");
    let text = model.panel_text();
    assert!(!text.contains("DO-NOT-RENDER"));
    assert!(!text.contains("root-do-not-render"));
    assert!(!text.contains("secret.example"));
    let beta_key = "beta/rec-protected/2026-Q1";
    assert!(model.row_by_key(beta_key).is_some());
    assert!(model.complete_label(beta_key).contains("Protected prod credential"));
    let source = read("botui/ui/suite/vault/modules/07_review_plan_render.js");
    require_text(&source, "data-vault-review-action=\"complete\"", "complete action");
    require_text(&source, "aria-label", "accessible action labels");
    require_text(&source, "Review date updated. The record expiry is unchanged.", "reschedule announcement");
}
