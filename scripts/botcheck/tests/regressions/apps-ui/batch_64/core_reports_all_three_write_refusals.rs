use super::sheet_find_model::{build_changes, collect_matches};
use super::support::{require_match, require_text, suite};
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    Committed,
    Conflict,
    Rejected,
    Pending,
}

#[derive(Clone, Debug)]
struct Request {
    cell_ref: String,
    key: String,
    after: String,
    before: String,
    spans: usize,
    reply: Option<Value>,
}

struct OutcomeModel {
    cells: BTreeMap<String, String>,
    original: BTreeMap<String, String>,
    query: String,
    replacement: String,
    match_case: bool,
    requests: Vec<Request>,
    undo_before: usize,
    undo_recorded: usize,
    undo_cancelled: usize,
    status: String,
    selected: Option<String>,
}

impl OutcomeModel {
    fn new(cells: &[(&str, &str)]) -> Self {
        let mut map = BTreeMap::new();
        for (key, value) in cells {
            map.insert((*key).to_string(), (*value).to_string());
        }
        Self {
            original: map.clone(),
            cells: map,
            query: "Blue".to_string(),
            replacement: "Green".to_string(),
            match_case: false,
            requests: Vec::new(),
            undo_before: 0,
            undo_recorded: 0,
            undo_cancelled: 0,
            status: String::new(),
            selected: None,
        }
    }

    fn start_replace_all(&mut self) {
        let matches = collect_matches(&self.cells, &self.query, self.match_case);
        let changes = build_changes(&matches, &self.replacement);
        self.undo_before += 1;
        for change in changes {
            self.requests.push(Request {
                cell_ref: change.cell_ref,
                key: change.key,
                after: change.after,
                before: change.before,
                spans: change.spans,
                reply: None,
            });
        }
    }

    fn reply(&mut self, cell_ref: &str, value: Value) {
        for request in &mut self.requests {
            if request.cell_ref == cell_ref && request.reply.is_none() {
                request.reply = Some(value);
                return;
            }
        }
        assert!(false, "an updateCell request targets {cell_ref}");
    }

    fn reply_all(&mut self, value: Value) {
        for request in &mut self.requests {
            request.reply = Some(value.clone());
        }
    }

    fn classify(result: &Value) -> Outcome {
        if result.is_null() {
            return Outcome::Rejected;
        }
        if result.get("queued").and_then(Value::as_bool) == Some(true) {
            return Outcome::Pending;
        }
        if result.get("stale").and_then(Value::as_bool) == Some(true) {
            return Outcome::Conflict;
        }
        if result.get("success").and_then(Value::as_bool) == Some(true) {
            Outcome::Committed
        } else {
            Outcome::Rejected
        }
    }

    fn finish_replace_all(&mut self) -> bool {
        let mut committed = 0usize;
        let mut replaced = 0usize;
        let mut rejected = 0usize;
        let mut pending = 0usize;
        for request in &self.requests {
            let result = match request.reply.clone() {
                Some(value) => value,
                None => Value::Null,
            };
            let outcome = Self::classify(&result);
            match outcome {
                Outcome::Committed | Outcome::Pending => {
                    self.cells
                        .insert(request.key.clone(), request.after.clone());
                }
                Outcome::Conflict | Outcome::Rejected => {
                    if let Some(before) = self.original.get(&request.key) {
                        self.cells.insert(request.key.clone(), before.clone());
                    }
                }
            }
            match outcome {
                Outcome::Committed => {
                    committed += 1;
                    replaced += request.spans;
                }
                Outcome::Pending => pending += 1,
                Outcome::Conflict | Outcome::Rejected => rejected += 1,
            }
        }
        let suffix = if pending > 0 {
            format!(" · {pending} cell(s) waiting for network")
        } else {
            String::new()
        };
        let rejected_suffix = if rejected > 0 {
            format!(" · {rejected} cell(s) rejected")
        } else {
            String::new()
        };
        self.status = format!("Replaced {replaced} occurrences{suffix}{rejected_suffix}");
        if committed > 0 {
            self.undo_recorded += 1;
        } else {
            self.undo_cancelled += 1;
        }
        committed > 0 && rejected == 0 && pending == 0
    }

    fn start_single_replace(&mut self) -> bool {
        let matches = collect_matches(&self.cells, &self.query, self.match_case);
        let current = match matches.first() {
            Some(item) => item.clone(),
            None => return false,
        };
        self.selected = Some(current.cell_ref.clone());
        let changes = build_changes(&[current], &self.replacement);
        if let Some(change) = changes.into_iter().next() {
            self.requests.push(Request {
                cell_ref: change.cell_ref,
                key: change.key,
                after: change.after,
                before: change.before,
                spans: change.spans,
                reply: None,
            });
        }
        true
    }

    fn finish_single_replace(&mut self) -> bool {
        let request = match self.requests.first().cloned() {
            Some(request) => request,
            None => return false,
        };
        let result = match request.reply.clone() {
            Some(value) => value,
            None => Value::Null,
        };
        let outcome = Self::classify(&result);
        if outcome == Outcome::Committed {
            self.cells.insert(request.key, request.after);
            self.status = "Replaced 1 occurrences".to_string();
            true
        } else {
            if let Some(before) = self.original.get(&request.key) {
                self.cells.insert(request.key.clone(), before.clone());
            }
            let message = result
                .get("error")
                .and_then(Value::as_str)
                .map(str::to_string);
            self.status = match message {
                Some(value) => value,
                None => "1 cell(s) rejected".to_string(),
            };
            false
        }
    }

    fn values(&self) -> BTreeMap<String, String> {
        self.cells.clone()
    }
}

const A1_A3: [(&str, &str); 3] = [
    ("0,0", "Blue"),
    ("1,0", "Blue"),
    ("2,0", "Blue"),
];

#[test]
fn core_reports_all_three_write_refusals() {
    let core = suite("sheet/js/modules-sheet-advanced/20a_find_replace_core.js");
    require_text(&core, "function classify(result)", "outcome classifier");
    require_match(&core, r#"return "rejected""#, "null/refusal path");
    require_match(&core, r#"return "pending""#, "queued path");
    require_match(&core, r#"return "conflict""#, "stale path");
    require_text(&core, "summary.rejected += 1", "rejected summary");
    require_text(&core, "undo.cancelBulk()", "all-refused undo cancellation");
}

#[test]
fn stale_write_keeps_old_value_and_is_counted_as_rejected() {
    let mut app = OutcomeModel::new(&A1_A3);
    app.start_replace_all();
    assert_eq!(app.requests.len(), 3, "three cells are written");
    app.reply("A1", json!({ "success": true, "seq": 1 }));
    app.reply(
        "A2",
        json!({
            "ok": false,
            "stale": true,
            "code": "sheet_write_stale",
            "error": "This cell changed after you last synced",
            "conflict": { "seq": 7, "value": "Blue" }
        }),
    );
    app.reply("A3", json!({ "success": true, "seq": 2 }));
    let result = app.finish_replace_all();
    let shown = app.values();
    assert_eq!(shown.get("0,0").map(String::as_str), Some("Green"));
    assert_eq!(shown.get("1,0").map(String::as_str), Some("Blue"));
    assert_eq!(shown.get("2,0").map(String::as_str), Some("Green"));
    assert!(app.status.contains("Replaced 2 occurrences"), "{}", app.status);
    assert!(app.status.contains("1 cell(s) rejected"), "{}", app.status);
    assert_eq!(
        (app.undo_before, app.undo_recorded, app.undo_cancelled),
        (1, 1, 0)
    );
    assert!(!result, "a partial refusal must not report success");
}

#[test]
fn locally_refused_null_write_is_restored_and_rejected() {
    let mut app = OutcomeModel::new(&A1_A3);
    app.start_replace_all();
    assert_eq!(app.requests.len(), 3);
    app.reply("A1", json!({ "success": true }));
    app.reply("A2", Value::Null);
    app.reply("A3", json!({ "success": true }));
    let result = app.finish_replace_all();
    let shown = app.values();
    assert_eq!(shown.get("0,0").map(String::as_str), Some("Green"));
    assert_eq!(shown.get("2,0").map(String::as_str), Some("Green"));
    assert_eq!(shown.get("1,0").map(String::as_str), Some("Blue"));
    assert!(app.status.contains("Replaced 2 occurrences"), "{}", app.status);
    assert!(app.status.contains("1 cell(s) rejected"), "{}", app.status);
    assert_eq!(app.undo_recorded, 1);
    assert!(!result, "a validation refusal must not report success");
}

#[test]
fn when_every_write_is_refused_nothing_is_painted_or_replaced() {
    let mut app = OutcomeModel::new(&A1_A3);
    app.start_replace_all();
    assert_eq!(app.requests.len(), 3);
    app.reply_all(json!({ "ok": false, "error": "write refused" }));
    let result = app.finish_replace_all();
    let shown = app.values();
    assert_eq!(shown.get("0,0").map(String::as_str), Some("Blue"));
    assert_eq!(shown.get("1,0").map(String::as_str), Some("Blue"));
    assert_eq!(shown.get("2,0").map(String::as_str), Some("Blue"));
    assert!(app.status.contains("Replaced 0 occurrences"), "{}", app.status);
    assert!(app.status.contains("3 cell(s) rejected"), "{}", app.status);
    assert_eq!((app.undo_recorded, app.undo_cancelled), (0, 1));
    assert!(!result, "an all-refused Replace All is not a success");
}

#[test]
fn offline_write_stays_visible_but_counts_as_pending_not_replaced() {
    let mut app = OutcomeModel::new(&A1_A3);
    app.start_replace_all();
    assert_eq!(app.requests.len(), 3);
    app.reply("A1", json!({ "success": true }));
    app.reply("A2", json!({ "ok": false, "queued": true }));
    app.reply("A3", json!({ "success": true }));
    let result = app.finish_replace_all();
    assert_eq!(app.values().get("1,0").map(String::as_str), Some("Green"));
    assert!(app.status.contains("Replaced 2 occurrences"), "{}", app.status);
    assert!(
        app.status.contains("1 cell(s) waiting for network"),
        "{}",
        app.status
    );
    assert!(!result, "no final success while a write is pending");
}

#[test]
fn single_replace_reports_refusal_instead_of_marking_cell() {
    let mut app = OutcomeModel::new(&[("0,0", "Blue")]);
    assert!(app.start_single_replace(), "a match is selected");
    let cell_ref = match app.selected.clone() {
        Some(value) => value,
        None => String::new(),
    };
    assert_eq!(cell_ref, "A1");
    app.reply(
        "A1",
        json!({
            "ok": false,
            "stale": true,
            "error": "This cell changed after you last synced"
        }),
    );
    let result = app.finish_single_replace();
    assert_eq!(app.values().get("0,0").map(String::as_str), Some("Blue"));
    assert!(app.status.contains("This cell changed"), "{}", app.status);
    assert!(!result, "single Replace reports the refusal");
}
