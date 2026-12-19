//! Port of `issue_4137_office_save_receipt_scope_offline.js`.

use crate::apps_ui::batch_80::batch_common::common::Checks;
use crate::apps_ui::batch_80::batch_common::office_outcome::{body_from_headers, normalize, Outcome};
use serde_json::{Map, Value};

struct Host {
    hidden: bool,
    text: String,
    app_attr: Option<String>,
    status_attr: bool,
}

struct WindowNode {
    body_id: String,
    app: String,
    connected: bool,
    host: Host,
    status_text: String,
}

struct NoticeModel {
    windows: Vec<WindowNode>,
}

impl NoticeModel {
    fn new() -> Self {
        Self {
            windows: vec![
                WindowNode {
                    body_id: "window-body-docs".to_string(),
                    app: "docs".to_string(),
                    connected: true,
                    host: Host {
                        hidden: true,
                        text: String::new(),
                        app_attr: None,
                        status_attr: false,
                    },
                    status_text: "All changes saved".to_string(),
                },
                WindowNode {
                    body_id: "window-body-sheet".to_string(),
                    app: "sheet".to_string(),
                    connected: true,
                    host: Host {
                        hidden: true,
                        text: String::new(),
                        app_attr: None,
                        status_attr: false,
                    },
                    status_text: String::new(),
                },
            ],
        }
    }

    fn global_first_host_index(&self) -> Option<usize> {
        self.windows
            .iter()
            .enumerate()
            .find(|(_, window)| window.connected)
            .map(|(index, _)| index)
    }

    fn window_root(&self, app: &str) -> Option<usize> {
        let body_id = format!("window-body-{app}");
        let window_id = format!("window-{app}");
        for (index, window) in self.windows.iter().enumerate() {
            if !window.connected {
                continue;
            }
            if window.body_id == body_id || window.body_id == window_id {
                return Some(index);
            }
        }
        let mut marked = None;
        for (index, window) in self.windows.iter().enumerate() {
            if window.connected && window.app == app {
                marked = Some(index);
            }
        }
        marked
    }

    fn show(
        &mut self,
        response: &Value,
        app: Option<&str>,
        kind: &str,
        filename: Option<&str>,
        root_hint: Option<usize>,
    ) -> Option<Outcome> {
        if let Some(index) = root_hint {
            let connected = match self.windows.get(index) {
                Some(window) => window.connected,
                None => false,
            };
            if !connected {
                return None;
            }
        }
        let target_index = match root_hint {
            Some(index) => Some(index),
            None => match app {
                Some(name) => self.window_root(name),
                None => None,
            },
        };
        let index = match target_index {
            Some(value) => value,
            None => {
                if app.is_some() {
                    return None;
                }
                match self.global_first_host_index() {
                    Some(value) => value,
                    None => return None,
                }
            }
        };
        let outcome = normalize(response, app, kind, filename);
        let lines = outcome.receipt_lines();
        let window = match self.windows.get_mut(index) {
            Some(window) => window,
            None => return None,
        };
        window.host.hidden = false;
        window.host.text = lines.join("\n");
        window.host.status_attr = true;
        window.host.app_attr = app.map(str::to_string);
        Some(outcome)
    }

    fn from_headers(
        &mut self,
        headers: &[(&str, &str)],
        app: &str,
        filename: &str,
        root_hint: Option<usize>,
    ) -> Option<Outcome> {
        let body = body_from_headers(headers);
        self.show(&body, Some(app), "export", Some(filename), root_hint)
    }

    fn from_xhr(
        &mut self,
        status: u16,
        response_text: &str,
        app: &str,
        root_hint: Option<usize>,
    ) -> Option<Outcome> {
        let mut body = match serde_json::from_str::<Value>(response_text) {
            Ok(Value::Object(map)) => Value::Object(map),
            _ => Value::Object(Map::new()),
        };
        if status >= 400 {
            if let Value::Object(map) = &mut body {
                let error_text = match map.get("error").and_then(Value::as_str) {
                    Some(text) => text.to_string(),
                    None => match map.get("message").and_then(Value::as_str) {
                        Some(text) => text.to_string(),
                        None => format!("HTTP {status}"),
                    },
                };
                map.insert("success".to_string(), Value::Bool(false));
                map.insert("message".to_string(), Value::String(error_text));
            }
        }
        self.show(&body, Some(app), "save", None, root_hint)
    }

    fn host_count(&self) -> usize {
        self.windows
            .iter()
            .filter(|window| window.connected && window.host.status_attr)
            .count()
    }

    fn remove_sheet(&mut self) {
        for window in &mut self.windows {
            if window.app == "sheet" && window.connected {
                window.connected = false;
                break;
            }
        }
    }

    fn reopen_sheet(&mut self) -> usize {
        self.windows.push(WindowNode {
            body_id: "window-body-sheet-2".to_string(),
            app: "sheet".to_string(),
            connected: true,
            host: Host {
                hidden: true,
                text: String::new(),
                app_attr: None,
                status_attr: false,
            },
            status_text: String::new(),
        });
        self.windows.len() - 1
    }
}

pub fn run(checks: &mut Checks) {
    let root = crate::apps_ui::batch_80::batch_common::common::repo_root();
    let notice_js = checks.read(&root, "botui/ui/suite/js/office-save-notice.js");
    checks.contains_in(&notice_js, "var HOST_ATTR = \"data-office-save-status\"", "scoped host marker");
    checks.contains_in(&notice_js, "var APP_ATTR = \"data-gb-office-app\"", "scoped app marker");
    checks.contains_in(&notice_js, "function windowRoot(", "window root resolution exists");
    checks.contains_in(&notice_js, "function findHost(", "scoped host lookup exists");
    checks.contains_in(&notice_js, "function fromXhr(", "XHR routing exists");
    checks.contains_in(&notice_js, "function fromHeaders(", "header routing exists");

    let mut model = NoticeModel::new();
    let docs_index = match model.window_root("docs") {
        Some(index) => index,
        None => 0,
    };
    let sheet_index = match model.window_root("sheet") {
        Some(index) => index,
        None => 1,
    };
    checks.check(
        model.global_first_host_index() == Some(docs_index),
        "precondition: document-wide lookup resolves the Docs window",
    );
    checks.check(docs_index != sheet_index, "precondition: Docs and Sheet each own a host");
    checks.check(
        model.window_root("docs") == Some(docs_index)
            && model.windows[docs_index].body_id == "window-body-docs",
        "the Docs window root is addressable by app id",
    );
    checks.check(
        model.window_root("sheet") == Some(sheet_index)
            && model.windows[sheet_index].body_id == "window-body-sheet",
        "the Sheet window root is addressable by app id",
    );

    let workbook = serde_json::json!({
        "success": true,
        "id": "wb-4137",
        "target": { "bucket": "bot.gbai", "path": "budget.gbsheet.xlsx", "in_place": true },
        "fidelity": "in_place"
    });
    let _ = model.show(&workbook, Some("sheet"), "save", None, None);
    checks.check(!model.windows[sheet_index].host.hidden, "the Sheet receipt is visible");
    checks.check(
        model.windows[sheet_index].host.text.contains("Written in place: budget.gbsheet.xlsx"),
        "the Sheet receipt names the workbook",
    );
    checks.check(
        model.windows[sheet_index].host.app_attr.as_deref() == Some("sheet"),
        "the Sheet receipt carries the app identity",
    );
    checks.check(
        model.windows[sheet_index].host.status_attr,
        "the Sheet host is marked as a notice host",
    );
    checks.check(model.windows[docs_index].host.hidden, "the Docs receipt stays hidden");
    checks.check(
        model.windows[docs_index].host.text.is_empty(),
        "the Docs receipt stays empty",
    );
    checks.check(
        model.windows[docs_index].status_text == "All changes saved",
        "the Docs status keeps its own independent text",
    );
    checks.check(
        model.windows[sheet_index].status_text.is_empty(),
        "the Sheet save did not write the Docs status bar",
    );
    checks.check(
        model.global_first_host_index() == Some(docs_index),
        "the receipt did not move the document-wide host",
    );

    let doc = serde_json::json!({
        "success": true,
        "id": "doc-4137",
        "target": { "bucket": "bot.gbai", "path": "notes.docx", "in_place": true },
        "fidelity": "in_place"
    });
    let _ = model.show(&doc, Some("docs"), "save", None, None);
    checks.check(
        !model.windows[docs_index].host.hidden,
        "the Docs receipt is visible after a Docs save",
    );
    checks.check(
        model.windows[docs_index].host.text.contains("Written in place: notes.docx"),
        "the Docs receipt names the document",
    );
    checks.check(
        model.windows[docs_index].host.app_attr.as_deref() == Some("docs"),
        "the Docs receipt carries the app identity",
    );
    checks.check(
        model.windows[sheet_index].host.text.contains("budget.gbsheet.xlsx"),
        "the Sheet receipt is preserved while Docs reports its own save",
    );

    let delayed = serde_json::json!({
        "success": true,
        "target": { "bucket": "bot.gbai", "path": "delayed.gbsheet.xlsx", "in_place": true },
        "fidelity": "in_place"
    });
    let _ = model.show(&delayed, Some("sheet"), "save", None, Some(sheet_index));
    checks.check(
        model.windows[sheet_index].host.text.contains("delayed.gbsheet.xlsx"),
        "the delayed reply lands in the originating Sheet window",
    );
    checks.check(
        !model.windows[docs_index].host.text.contains("delayed.gbsheet.xlsx"),
        "the delayed reply never reaches the focused Docs window",
    );
    checks.check(
        model.windows[docs_index].host.text.contains("notes.docx"),
        "the focused Docs window keeps its own receipt",
    );

    model.remove_sheet();
    let stale = serde_json::json!({
        "success": true,
        "target": { "bucket": "bot.gbai", "path": "stale.gbsheet.xlsx", "in_place": true },
        "fidelity": "in_place"
    });
    checks.check(
        model.show(&stale, Some("sheet"), "save", None, Some(sheet_index)).is_none(),
        "a reply for a disposed window renders nothing",
    );
    checks.check(
        model.show(&stale, Some("sheet"), "save", None, None).is_none(),
        "a reply without an origin root is dropped once the Sheet window is gone",
    );
    checks.check(
        !model.windows[docs_index].host.text.contains("stale.gbsheet.xlsx"),
        "the disposed window's reply never reaches Docs",
    );

    let reopened_index = model.reopen_sheet();
    let _ = model.show(&stale, Some("sheet"), "save", None, Some(sheet_index));
    checks.check(
        model.windows[reopened_index].host.hidden
            && model.windows[reopened_index].host.text.is_empty(),
        "a stale reply does not paint a reopened Sheet window",
    );
    checks.check(
        !model.windows[docs_index].host.text.contains("stale.gbsheet.xlsx"),
        "a stale reply does not paint Docs",
    );

    let sheet_root = model.window_root("sheet");
    checks.check(
        sheet_root == Some(reopened_index),
        "the reopened Sheet window is the current root",
    );
    let _ = model.from_headers(
        &[
            ("x-gb-xlsx-fidelity", "preserved"),
            ("x-gb-cells-preserved", "12"),
        ],
        "sheet",
        "budget.xlsx",
        sheet_root,
    );
    checks.check(
        model.windows[reopened_index].host.text.contains("File: budget.xlsx"),
        "an export receipt lands in the Sheet window",
    );
    checks.check(
        !model.windows[docs_index].host.text.contains("budget.xlsx"),
        "an export receipt never reaches Docs",
    );

    let xhr_body = serde_json::json!({
        "success": true,
        "target": { "bucket": "bot.gbai", "path": "xhr.gbsheet.xlsx", "in_place": true },
        "fidelity": "in_place"
    })
    .to_string();
    let _ = model.from_xhr(200, &xhr_body, "sheet", sheet_root);
    checks.check(
        model.windows[reopened_index].host.text.contains("xhr.gbsheet.xlsx"),
        "an XHR receipt lands in the Sheet window",
    );
    checks.check(
        !model.windows[docs_index].host.text.contains("xhr.gbsheet.xlsx"),
        "an XHR receipt never reaches Docs",
    );

    checks.check(
        model.host_count() == 2,
        "every rendered host carries the notice marker",
    );
    let host_pattern = "id=\"officeSaveStatus\"[^>]*role=\"status\"[^>]*aria-live=\"polite\"";
    checks.file_matches(
        &root,
        "botui/ui/suite/docs/docs.html",
        host_pattern,
        "docs.html keeps the shared status host",
    );
    checks.file_matches(
        &root,
        "botui/ui/suite/sheet/sheet.html",
        host_pattern,
        "sheet.html keeps the shared status host",
    );
    checks.file_matches(
        &root,
        "botui/ui/suite/slides/slides.html",
        host_pattern,
        "slides.html keeps the shared status host",
    );
}
