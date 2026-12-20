use super::support::OrAssert;
use super::support::{require_match, require_text, suite};
use std::collections::{BTreeMap, VecDeque};

const SIDEBAR_SOURCE: &str = "sheet/sheet-inline/01_sidebar_a.js";
const CONSTANTS_SOURCE: &str = "sheet/js/constants/01_constants.js";

#[derive(Clone, Debug, PartialEq, Eq)]
struct Sheet {
    id: String,
    name: String,
    a1: String,
}

fn sheet(id: &str, name: &str, a1: &str) -> Sheet {
    Sheet {
        id: id.to_string(),
        name: name.to_string(),
        a1: a1.to_string(),
    }
}

fn previous() -> Sheet {
    sheet("prev-id", "Budget", "keep me")
}

fn sheet_a() -> Sheet {
    sheet("a-id", "A", "A-only")
}

fn sheet_b() -> Sheet {
    sheet("b-id", "B", "B-only")
}

#[derive(Clone, Debug)]
struct OpenRecord {
    id: String,
    token: u64,
    previous_sheet: Option<Sheet>,
    previous_id: String,
}

#[derive(Clone, Debug)]
struct ErrorBox {
    role: String,
    message: String,
    retry_target: String,
}

#[derive(Clone, Debug)]
struct Inst {
    sheet_id: String,
    loaded_sheet: Option<Sheet>,
    last_loaded_sheet: Option<Sheet>,
    open_seq: u64,
    open_pending: bool,
    open_target: String,
    load_error: Option<String>,
}

struct SheetWindow {
    inst: Inst,
    global_loaded: Option<Sheet>,
    global_load_error: Option<String>,
    initial_id: String,
    host_html: String,
    error_box: Option<ErrorBox>,
    cells: BTreeMap<String, String>,
    pending: BTreeMap<String, VecDeque<OpenRecord>>,
    calls: Vec<String>,
}

impl SheetWindow {
    fn boot() -> Self {
        let prev = previous();
        let inst = Inst {
            sheet_id: prev.id.clone(),
            loaded_sheet: Some(prev.clone()),
            last_loaded_sheet: None,
            open_seq: 0,
            open_pending: false,
            open_target: String::new(),
            load_error: None,
        };
        let mut cells = BTreeMap::new();
        cells.insert("A1".to_string(), prev.a1.clone());
        Self {
            inst,
            global_loaded: Some(prev.clone()),
            global_load_error: None,
            initial_id: prev.id.clone(),
            host_html: String::new(),
            error_box: None,
            cells,
            pending: BTreeMap::new(),
            calls: Vec::new(),
        }
    }

    fn is_real_sheet_id(id: &str) -> bool {
        let value = id.trim();
        !value.is_empty() && value != "current" && value != "loading"
    }

    fn bind_sheet(&mut self, sheet_id: &str, loaded_sheet: Option<Sheet>) -> bool {
        let next_id = sheet_id.trim().to_string();
        let current_id = self
            .inst
            .loaded_sheet
            .as_ref()
            .map(|sheet| sheet.id.clone())
            .unwrap_or_else(|| self.inst.sheet_id.clone());
        if !Self::is_real_sheet_id(&next_id) && Self::is_real_sheet_id(&current_id) {
            return false;
        }
        self.inst.sheet_id = next_id;
        if let Some(sheet) = loaded_sheet {
            self.inst.loaded_sheet = Some(sheet);
        } else {
            self.inst.loaded_sheet = None;
        }
        self.global_loaded = self.inst.loaded_sheet.clone();
        self.initial_id = self.inst.sheet_id.clone();
        true
    }

    fn begin_open(&mut self, id: &str) -> u64 {
        self.inst.open_seq += 1;
        self.inst.open_pending = true;
        self.inst.open_target = id.to_string();
        self.inst.open_seq
    }

    fn is_open_current(&self, token: u64, id: &str) -> bool {
        if self.inst.open_seq != token || !self.inst.open_pending {
            return false;
        }
        self.inst.open_target.trim() == id.trim()
    }

    fn end_open(&mut self, token: u64) {
        if self.inst.open_seq != token {
            return;
        }
        self.inst.open_pending = false;
        self.inst.open_target.clear();
    }

    fn render_workbook(&mut self, sheet: &Sheet) {
        self.cells.clear();
        self.cells.insert("A1".to_string(), sheet.a1.clone());
        self.error_box = None;
    }

    fn open(&mut self, id: &str) {
        if self.inst.loaded_sheet.is_some() {
            self.inst.last_loaded_sheet = self.inst.loaded_sheet.clone();
        }
        let previous_pending = self.inst.open_pending;
        let previous_sheet = self
            .inst
            .loaded_sheet
            .clone()
            .or_else(|| {
                if previous_pending {
                    self.inst.last_loaded_sheet.clone()
                } else {
                    None
                }
            })
            .or_else(|| self.global_loaded.clone());
        let previous_id = match &previous_sheet {
            Some(sheet) => sheet.id.clone(),
            None if !previous_pending => {
                if !self.inst.sheet_id.is_empty() {
                    self.inst.sheet_id.clone()
                } else {
                    String::new()
                }
            }
            None => String::new(),
        };
        let token = self.begin_open(id);
        self.bind_sheet(id, None);
        self.initial_id = id.to_string();
        self.host_html = "<div>Loading...</div>".to_string();
        self.error_box = None;
        self.calls.push(format!("/api/sheet/load?id={}", super::support::url_encode(id)));
        self.pending
            .entry(id.to_string())
            .or_default()
            .push_back(OpenRecord {
                id: id.to_string(),
                token,
                previous_sheet,
                previous_id,
            });
    }

    fn reply_success(&mut self, id: &str, sheet: Sheet) {
        let record = self
            .pending
            .get_mut(id)
            .and_then(|queue| queue.pop_front())
            .unwrap_or_else(|| { assert!(false, "no pending read for {id}"); loop {} });
        if !self.is_open_current(record.token, id) {
            return;
        }
        let sheet_id = sheet.id.clone();
        self.bind_sheet(&sheet_id, Some(sheet.clone()));
        self.inst.load_error = None;
        self.inst.last_loaded_sheet = Some(sheet.clone());
        self.end_open(record.token);
        self.global_loaded = Some(sheet.clone());
        self.global_load_error = None;
        self.render_workbook(&sheet);
        self.host_html.clear();
    }

    fn reply_failure(&mut self, id: &str) {
        let record = self
            .pending
            .get_mut(id)
            .and_then(|queue| queue.pop_front())
            .unwrap_or_else(|| { assert!(false, "no pending read for {id}"); loop {} });
        if !self.is_open_current(record.token, id) {
            return;
        }
        self.end_open(record.token);
        let mut restored = false;
        if !record.previous_id.is_empty()
            && Self::is_real_sheet_id(&record.previous_id)
            && record.previous_sheet.is_some()
        {
            let prev = record.previous_sheet.clone().or_assert("previous sheet");
            self.bind_sheet(&record.previous_id, Some(prev.clone()));
            restored = true;
        } else {
            self.inst.loaded_sheet = None;
            self.inst.sheet_id.clear();
            self.global_loaded = None;
            self.initial_id.clear();
        }
        if !record.previous_id.is_empty() {
            self.initial_id = record.previous_id.clone();
        } else {
            self.initial_id.clear();
        }
        if let Some(prev) = &record.previous_sheet {
            self.inst.load_error = None;
            self.global_loaded = Some(prev.clone());
            self.global_load_error = None;
            self.render_workbook(prev);
        } else {
            let message = "The workbook could not be read from storage. Nothing was changed — retry.".to_string();
            self.inst.load_error = Some(message.clone());
            self.global_load_error = Some(message);
        }
        if !restored {
            self.cells.clear();
        }
        self.error_box = Some(ErrorBox {
            role: "alert".to_string(),
            message: "The workbook could not be read from storage. Nothing was changed — retry.".to_string(),
            retry_target: id.to_string(),
        });
    }

    fn retry_click(&mut self) {
        let target = self
            .error_box
            .as_ref()
            .map(|boxed| boxed.retry_target.clone())
            .unwrap_or_default();
        if !target.is_empty() {
            self.open(&target);
        }
    }

    fn error_box(&self) -> Option<&ErrorBox> {
        self.error_box.as_ref()
    }
}

fn assert_b(app: &SheetWindow) {
    let inst = &app.inst;
    assert_eq!(
        inst.loaded_sheet.as_ref().map(|sheet| sheet.id.as_str()),
        Some(sheet_b().id.as_str()),
        "B stays the loaded workbook"
    );
    assert_eq!(inst.sheet_id, sheet_b().id, "B stays the bound id");
    assert_eq!(
        inst.loaded_sheet.as_ref().map(|sheet| sheet.name.as_str()),
        Some("B"),
        "B keeps its workbook name"
    );
    assert_eq!(
        app.global_loaded.as_ref().map(|sheet| sheet.id.as_str()),
        Some(sheet_b().id.as_str()),
        "B stays the window document"
    );
    assert_eq!(app.initial_id, sheet_b().id, "B stays the save target");
    assert_eq!(inst.load_error, None, "B is not marked as failed load");
    assert_eq!(app.global_load_error, None, "no stale error published for A");
    assert_eq!(app.cells.get("A1").map(String::as_str), Some("B-only"), "B cell rendered");
    assert!(app.error_box().is_none(), "no error/Retry replaces B");
}

#[test]
fn source_tokens_guard_success_failure_and_retry() {
    let source = suite(SIDEBAR_SOURCE);
    let constants = suite(CONSTANTS_SOURCE);
    require_text(&source, "var openToken = (typeof D.beginSheetOpen === \"function\") ? D.beginSheetOpen(ctx.inst, id) : null;", "open token started");
    require_text(&source, "return D.isSheetOpenCurrent(ctx.inst, openToken, id);", "ownership helper");
    require_text(&source, "if (!ownsOpen()) return;", "success path checks ownership");
    require_text(
        &source,
        "if (typeof De.isSheetOpenCurrent === \"function\" && !De.isSheetOpenCurrent(ctx.inst, openToken, id)) return;",
        "failure path ignores stale opens",
    );
    require_text(&source, "De.bindSheet(ctx.inst, previousId, previousSheet);", "failure restores previous binding");
    require_text(&source, "if (previousSheet) gbSheetRenderWorkbook(ctx, host, previousSheet, null);", "failure repaints last good workbook");
    require_text(&source, "gbSheetShowLoadError(host, {", "failure surfaces error box");
    require_text(&source, "onRetry: function () { loadSheet(id, cell); }", "Retry targets failed request");
    require_text(&source, "box.className = 'gb-sheet-load-error';", "error box class");
    require_text(&source, "retryLoad.addEventListener('click', function () { info.onRetry(); });", "retry click handler");
    require_text(&constants, "inst.openPending = true;", "open pending flag");
    require_text(&constants, "inst.openTarget = String(requestedId == null ? \"\" : requestedId);", "open target recorded");
    require_text(&constants, "if (inst.openSeq !== token || inst.openPending !== true) return false;", "token generation check");
    require_match(&constants, r#"String\(inst\.openTarget \|\| \"\"\)\.trim\(\) !== target"#, "target id check");
}

#[test]
fn late_failure_for_a_cannot_replace_successfully_opened_b() {
    let mut app = SheetWindow::boot();
    app.open("A");
    app.open("B");
    app.reply_success("B", sheet_b());
    assert_b(&app);
    app.reply_failure("A");
    assert_b(&app);
    assert_eq!(app.calls.len(), 2, "only A and B were read");
}

#[test]
fn failure_while_b_pending_has_no_side_effect() {
    let mut app = SheetWindow::boot();
    app.open("A");
    app.open("B");
    app.reply_failure("A");
    assert!(app.inst.open_pending, "B still pending");
    assert_eq!(app.inst.open_target, "B", "B owns open generation");
    assert!(app.error_box().is_none(), "A cannot surface error while B pending");
    assert!(app.host_html.contains("Loading"), "B loading state preserved");
    app.reply_success("B", sheet_b());
    assert_b(&app);
}

#[test]
fn late_success_for_a_cannot_replace_b_either() {
    let mut app = SheetWindow::boot();
    app.open("A");
    app.open("B");
    app.reply_success("B", sheet_b());
    assert_b(&app);
    app.reply_success("A", sheet_a());
    assert_b(&app);
}

#[test]
fn newest_open_failure_restores_last_good_and_retries_only_that_request() {
    let mut app = SheetWindow::boot();
    app.open("A");
    app.open("B");
    app.reply_failure("A");
    app.reply_failure("B");
    assert_eq!(
        app.inst.loaded_sheet.as_ref().map(|sheet| sheet.id.as_str()),
        Some(previous().id.as_str()),
        "Budget restored, not failed A"
    );
    assert_eq!(app.inst.sheet_id, previous().id, "Budget is save target");
    assert_eq!(
        app.global_loaded.as_ref().map(|sheet| sheet.id.as_str()),
        Some(previous().id.as_str()),
        "Budget stays window document"
    );
    assert_eq!(app.cells.get("A1").map(String::as_str), Some("keep me"), "Budget cell rendered");
    let boxed = app.error_box().or_assert("B genuine failure visible");
    assert_eq!(boxed.role, "alert", "failure announced");
    assert!(!boxed.message.is_empty(), "failure carries explanatory copy");
    assert!(!boxed.retry_target.is_empty(), "B failure offers Retry");
    app.retry_click();
    assert_eq!(app.calls.len(), 3, "Retry issued one read");
    assert!(app.calls[2].contains("id=B"), "Retry targets B: {}", app.calls[2]);
}
