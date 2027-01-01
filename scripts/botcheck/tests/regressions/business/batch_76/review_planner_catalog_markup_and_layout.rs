use super::*;
use super::super::support::{require_locale_key, require_match, require_text, read, suite};
use std::collections::{BTreeMap, BTreeSet};

impl ReviewModel {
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
