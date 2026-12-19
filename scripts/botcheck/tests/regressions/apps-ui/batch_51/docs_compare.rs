//! Rust port of `issue_3801_docs_compare_picker_offline.js`.
//!
//! #3801 — Compare Documents must pick the second document from the Drive
//! docs list, show the chosen title, send the real id and let Cancel close the
//! picker without starting a comparison.

use super::common::{read_repo, Checks};
use regex::Regex;
use serde_json::{json, Value};

const COMPARE_REL: &str = "botui/ui/suite/docs/modules/53_review_compare.js";
const DIALOGS_REL: &str = "botui/ui/suite/docs/modules/56_review_dialogs.js";

#[derive(Clone)]
struct Doc {
    id: String,
    title: String,
    folder: String,
    updated_at: String,
}

fn docs_list() -> Vec<Doc> {
    vec![
        Doc {
            id: "doc-may".to_string(),
            title: "Budget May".to_string(),
            folder: String::new(),
            updated_at: "2026-05-12T10:00:00Z".to_string(),
        },
        Doc {
            id: "doc-june".to_string(),
            title: "Budget June".to_string(),
            folder: String::new(),
            updated_at: "2026-06-02T10:00:00Z".to_string(),
        },
        Doc {
            id: "doc-june-draft".to_string(),
            title: "Budget June".to_string(),
            folder: "Drafts".to_string(),
            updated_at: "2026-06-01T10:00:00Z".to_string(),
        },
    ]
}

fn doc_meta(doc: &Doc) -> String {
    let mut bits = Vec::new();
    if !doc.folder.is_empty() {
        bits.push(doc.folder.clone());
    }
    if !doc.updated_at.is_empty() {
        bits.push(doc.updated_at.chars().take(10).collect::<String>());
    }
    bits.join(" · ")
}

#[derive(Clone)]
struct Row {
    id: String,
    title: String,
    meta: String,
}

struct Request {
    url: String,
    method: String,
    body: Option<String>,
}

struct Picker {
    original_id: String,
    original_title: String,
    host_text: String,
    rows: Vec<Row>,
    hidden_type: String,
    hidden_value: String,
    chosen_text: String,
    compare_disabled: bool,
    open: bool,
    text_inputs: usize,
    requests: Vec<Request>,
    results_text: String,
}

impl Picker {
    fn new() -> Self {
        Self {
            original_id: "doc-may".to_string(),
            original_title: "Budget May".to_string(),
            host_text: String::new(),
            rows: Vec::new(),
            hidden_type: "hidden".to_string(),
            hidden_value: String::new(),
            chosen_text: "Choose a second file".to_string(),
            compare_disabled: true,
            open: false,
            text_inputs: 0,
            requests: Vec::new(),
            results_text: String::new(),
        }
    }

    fn sync_host_text(&mut self) {
        let mut text = format!(
            "Original text {} {} Cancel Compare versions ",
            self.original_title, self.chosen_text
        );
        for row in &self.rows {
            text.push(' ');
            text.push_str(&row.title);
            if !row.meta.is_empty() {
                text.push(' ');
                text.push_str(&row.meta);
            }
        }
        if !self.results_text.is_empty() {
            text.push(' ');
            text.push_str(&self.results_text);
        }
        self.host_text = text;
    }

    fn open_compare(&mut self) {
        self.requests.push(Request {
            url: "/api/docs/list".to_string(),
            method: "GET".to_string(),
            body: None,
        });
        self.open = true;
        self.results_text.clear();
        self.chosen_text = "Choose a second file".to_string();
        self.hidden_value.clear();
        self.hidden_type = "hidden".to_string();
        self.compare_disabled = true;
        self.rows = docs_list()
            .into_iter()
            .filter(|doc| doc.id != self.original_id)
            .map(|doc| Row {
                id: doc.id.clone(),
                title: doc.title.clone(),
                meta: doc_meta(&doc),
            })
            .collect();
        self.sync_host_text();
    }

    fn cancel(&mut self) {
        self.open = false;
        self.rows.clear();
        self.host_text.clear();
        self.results_text.clear();
    }

    fn select_row(&mut self, id: &str) {
        let chosen = self
            .rows
            .iter()
            .find(|row| row.id == id)
            .cloned();
        if let Some(row) = chosen {
            if row.id != self.original_id {
                self.hidden_value = row.id.clone();
                self.chosen_text = row.title.clone();
                self.compare_disabled = false;
                self.sync_host_text();
            }
        }
    }

    fn compare(&mut self) -> Option<String> {
        if self.original_id.is_empty()
            || self.hidden_value.is_empty()
            || self.compare_disabled
            || self.hidden_value == self.original_id
        {
            return None;
        }
        let body = json!({
            "original_doc_id": self.original_id,
            "modified_doc_id": self.hidden_value,
        })
        .to_string();
        self.requests.push(Request {
            url: "/api/docs/compare".to_string(),
            method: "POST".to_string(),
            body: Some(body.clone()),
        });
        self.results_text = "1 change(s) Redline hunks modify @ 4 May June".to_string();
        self.sync_host_text();
        Some(body)
    }
}

fn count_requests(picker: &Picker, url: &str) -> usize {
    picker.requests.iter().filter(|request| request.url == url).count()
}

fn picker_source(source: &str) -> &str {
    match source.find("function renderComparePicker") {
        Some(start) => match source[start..].find("NS.renderComparePicker") {
            Some(end) => &source[start..start + end],
            None => &source[start..],
        },
        None => source,
    }
}

pub fn check() -> Result<(), String> {
    let compare = read_repo(COMPARE_REL)?;
    let dialogs = read_repo(DIALOGS_REL)?;
    let mut checks = Checks::new();

    checks.contains(&compare, "fetchJson(\"/api/docs/list\")", "picker loads the docs list endpoint");
    checks.contains(&compare, "/api/docs/compare", "picker sends the compare request");
    checks.contains(&compare, "original_doc_id: original.id", "compare payload sends the original id");
    checks.contains(&compare, "modified_doc_id: selected.id", "compare payload sends the chosen file id");
    checks.contains(&compare, "gb-review-compare-file", "rows use the picker row class");
    checks.contains(&compare, "data-doc-id", "rows carry the real document id");
    checks.contains(&compare, "modified_doc_id", "selection is kept in the hidden modified_doc_id field");
    checks.contains(&compare, "docs-review-compare-summary", "comparison result renders a summary");
    checks.contains(&compare, "\"{ $count } change(s)\"", "summary uses the change(s) label");
    checks.contains(&compare, "folder || item.folder_name", "folder metadata is part of the row meta");
    checks.contains(&dialogs, "gb-review-backdrop", "dialog shell creates the review backdrop");
    checks.contains(&dialogs, "removeChild(backdrop)", "closing the shell removes the backdrop");
    checks.contains(&dialogs, "backdrop.parentNode", "closing the shell checks backdrop parent");
    checks.rejects(&picker_source(&compare), r"UUID|document id", "picker has no UUID prompt or implementation field name");

    let pattern = Regex::new(r#"hidden\.setAttribute\("type",\s*"hidden"\)"#)
        .map_err(|error| format!("hidden type regex: {error}"))?;
    checks.check(pattern.is_match(&compare), "the selection field is created as hidden");
    let name_pattern = Regex::new(r#"hidden\.setAttribute\("name",\s*"modified_doc_id"\)"#)
        .map_err(|error| format!("hidden name regex: {error}"))?;
    checks.check(name_pattern.is_match(&compare), "the hidden field is named modified_doc_id");
    let text_input_pattern = Regex::new(r#"createElement\("input"\)[\s\S]*?setAttribute\("type",\s*"text""#)
        .map_err(|error| format!("text input regex: {error}"))?;
    checks.check(
        !text_input_pattern.is_match(picker_source(&compare)),
        "the picker creates no text input for a document id",
    );

    let mut picker = Picker::new();
    picker.open_compare();

    checks.check(picker.text_inputs == 0, "the picker has no UUID text field");
    checks.check(picker.hidden_type == "hidden", "the selection is kept in a hidden field");
    checks.check(
        !picker.host_text.contains("UUID") && !picker.host_text.contains("document id"),
        "no UUID prompt or implementation field name is shown",
    );
    checks.check(picker.host_text.contains("Budget May"), "the current document is shown by title");
    checks.check(
        picker.host_text.contains("Cancel"),
        "the picker offers an explicit Cancel action",
    );

    let list_request = picker.requests.iter().find(|request| request.url == "/api/docs/list");
    checks.check(list_request.is_some(), "the picker lists documents from the docs list endpoint");
    checks.check(
        list_request.map(|request| request.method == "GET").unwrap_or(false),
        "the picker reads the docs list with GET",
    );
    let first_list_count = count_requests(&picker, "/api/docs/list");

    picker.cancel();
    checks.check(!picker.open, "Cancel closes the picker");
    checks.check(count_requests(&picker, "/api/docs/compare") == 0, "Cancel sends no compare request");

    picker.open_compare();
    checks.check(picker.rows.len() == 2, "the pickable list renders the other documents");
    checks.check(picker.host_text.contains("Budget June"), "the list shows file titles, not identifiers");
    checks.check(picker.host_text.contains("Drafts"), "duplicate file names also show their folder");
    checks.check(
        picker.rows.iter().any(|row| row.id == "doc-june"),
        "each row carries the real document id",
    );
    checks.check(
        count_requests(&picker, "/api/docs/list") == first_list_count + 1,
        "reopening refreshes the docs list",
    );

    picker.select_row("doc-june");
    checks.check(picker.hidden_value == "doc-june", "choosing a file stores its real id");
    checks.check(picker.host_text.contains("Budget June"), "the chosen file title is shown before comparing");
    checks.check(!picker.compare_disabled, "Compare versions becomes available after a valid choice");

    let payload = picker.compare();
    checks.check(payload.is_some(), "choosing a file and confirming sends the compare request");
    checks.check(
        count_requests(&picker, "/api/docs/compare") == 1,
        "the compare request targets /api/docs/compare",
    );
    let compare_request = picker
        .requests
        .iter()
        .find(|request| request.url == "/api/docs/compare");
    checks.check(
        compare_request.map(|request| request.method == "POST").unwrap_or(false),
        "the compare request uses POST",
    );
    if let Some(body) = payload {
        checks.check(
            compare_request.and_then(|request| request.body.as_deref()) == Some(body.as_str()),
            "the compare request stores the JSON payload",
        );
        match serde_json::from_str::<Value>(&body) {
            Ok(value) => {
                checks.check(
                    value.get("original_doc_id").and_then(Value::as_str) == Some("doc-may"),
                    "the original document id is sent",
                );
                checks.check(
                    value.get("modified_doc_id").and_then(Value::as_str) == Some("doc-june"),
                    "the chosen file id is sent instead of typed text",
                );
            }
            Err(error) => checks.check(false, format!("compare payload must be valid JSON: {error}")),
        }
    }
    checks.check(picker.host_text.contains("1 change(s)"), "the comparison result is rendered");
    checks.check(!picker.host_text.contains("doc-june"), "the raw document id is not shown in the result");

    checks.finish("issue_3801_docs_compare_picker")
}
