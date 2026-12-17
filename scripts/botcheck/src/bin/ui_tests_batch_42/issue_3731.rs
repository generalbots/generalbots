use super::support::OrAssert;
use super::support::{require_match, require_text, suite};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Sheet {
    id: String,
    name: String,
    worksheets: Vec<Worksheet>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Worksheet {
    name: String,
    cells: BTreeMap<String, String>,
}

impl Sheet {
    fn previous() -> Self {
        let mut cells = BTreeMap::new();
        cells.insert("A1".to_string(), "keep me".to_string());
        Self {
            id: "prev-id".to_string(),
            name: "Budget".to_string(),
            worksheets: vec![Worksheet {
                name: "Sheet1".to_string(),
                cells,
            }],
        }
    }

    fn empty() -> Self {
        Self {
            id: "empty-id".to_string(),
            name: "Empty".to_string(),
            worksheets: vec![Worksheet {
                name: "Sheet1".to_string(),
                cells: BTreeMap::new(),
            }],
        }
    }
}

#[derive(Clone, Debug)]
struct LoadError {
    message: String,
    requested_id: String,
}

#[derive(Clone, Debug)]
struct ErrorBox {
    role: String,
    message: String,
    hint: String,
    retry_target: String,
}

#[derive(Clone, Debug)]
struct SheetApp {
    sheet_id: String,
    loaded_sheet: Option<Sheet>,
    load_error: Option<LoadError>,
    initial_id: Option<String>,
    calls: Vec<String>,
    grid_cells: BTreeMap<String, String>,
    error_box: Option<ErrorBox>,
    toast: Option<String>,
}

fn is_real_sheet_id(id: &str) -> bool {
    let value = id.trim();
    !value.is_empty() && value != "current" && value != "loading"
}

impl SheetApp {
    fn new(loaded: Option<Sheet>) -> Self {
        let sheet_id = loaded
            .as_ref()
            .map_or_else(|| "current".to_string(), |sheet| sheet.id.clone());
        let grid_cells = loaded
            .as_ref()
            .and_then(|sheet| sheet.worksheets.first())
            .map_or_else(BTreeMap::new, |ws| ws.cells.clone());
        Self {
            sheet_id,
            loaded_sheet: loaded,
            load_error: None,
            initial_id: None,
            calls: Vec::new(),
            grid_cells,
            error_box: None,
            toast: None,
        }
    }

    fn open(&mut self, id: &str, response: Result<Sheet, String>) {
        self.calls
            .push(format!("/api/sheet/load?id={id}"));
        let previous = self.loaded_sheet.clone();
        match response {
            Ok(sheet) => {
                self.sheet_id = sheet.id.clone();
                self.loaded_sheet = Some(sheet.clone());
                self.load_error = None;
                self.initial_id = Some(sheet.id.clone());
                self.grid_cells = sheet
                    .worksheets
                    .first()
                    .map_or_else(BTreeMap::new, |ws| ws.cells.clone());
                self.error_box = None;
            }
            Err(message) => {
                if let Some(previous) = previous {
                    if is_real_sheet_id(&previous.id) {
                        self.sheet_id = previous.id.clone();
                        self.initial_id = Some(previous.id.clone());
                        self.loaded_sheet = Some(previous.clone());
                        self.load_error = None;
                        self.grid_cells = previous
                            .worksheets
                            .first()
                            .map_or_else(BTreeMap::new, |ws| ws.cells.clone());
                    }
                } else {
                    self.sheet_id.clear();
                    self.loaded_sheet = None;
                    self.initial_id = None;
                    self.load_error = Some(LoadError {
                        message: message.clone(),
                        requested_id: id.to_string(),
                    });
                    self.grid_cells.clear();
                }
                let kept = self.loaded_sheet.is_some();
                let hint = if kept {
                    "The previous workbook is still open and was not changed. Retry to open the requested file."
                } else {
                    "Nothing was opened and nothing can be saved. The Drive file is unchanged."
                };
                self.error_box = Some(ErrorBox {
                    role: "alert".to_string(),
                    message,
                    hint: hint.to_string(),
                    retry_target: id.to_string(),
                });
            }
        }
    }

    fn retry(&mut self, response: Result<Sheet, String>) {
        if let Some(target) = self
            .error_box
            .as_ref()
            .map(|box_info| box_info.retry_target.clone())
        {
            self.open(&target, response);
        }
    }

    fn save(&mut self) -> Option<bool> {
        if self.load_error.is_some() {
            self.toast = Some(
                "Not saved: this window has no document — the file failed to load.".to_string(),
            );
            return None;
        }
        self.calls.push("/api/sheet/save".to_string());
        Some(true)
    }

    fn save_posts(&self) -> usize {
        self.calls
            .iter()
            .filter(|url| url.contains("/api/sheet/save"))
            .count()
    }
}

#[test]
fn sheet_open_source_guards_keep_previous_binding_and_refuse_save() {
    let sidebar_a = suite("sheet/sheet-inline/01_sidebar_a.js");
    let sidebar_b = suite("sheet/sheet-inline/01_sidebar_b.js");
    let boot = suite("sheet/sheet-inline/02_boot.js");
    require_text(&sidebar_a, "function loadSheet(id, cell)", "loadSheet exists");
    require_text(
        &sidebar_a,
        "if (typeof D.isRealSheetId === \"function\" && !D.isRealSheetId(id)) return;",
        "only real sheet ids open",
    );
    require_text(
        &sidebar_a,
        "De.bindSheet(ctx.inst, previousId, previousSheet)",
        "failure restores previous workbook",
    );
    require_text(
        &sidebar_a,
        "De.clearSheetBinding(ctx.inst)",
        "failure without previous clears binding",
    );
    require_text(
        &sidebar_a,
        "var loadError = { message: message, requestedId: id };",
        "failure records requested id",
    );
    require_text(&sidebar_a, "box.className = 'gb-sheet-load-error';", "error box class");
    require_text(&sidebar_a, "box.setAttribute('role', 'alert');", "alert role");
    require_text(&sidebar_a, "if (typeof info.onRetry === \"function\")", "retry handler");
    require_text(
        &sidebar_a,
        "retryLoad.addEventListener('click', function () { info.onRetry(); });",
        "retry button re-runs load",
    );
    require_text(
        &sidebar_a,
        "preserveHost: !!previousSheet",
        "previous render is preserved",
    );
    require_text(
        &sidebar_b,
        "if (ctx.inst && ctx.inst.loadError) {",
        "save refuses a window with load failure",
    );
    require_text(
        &sidebar_b,
        "Not saved: this window has no document — the file failed to load.",
        "refusal names the user outcome",
    );
    require_text(
        &boot,
        "if (typeof De.clearSheetBinding === 'function') De.clearSheetBinding(inst);",
        "boot failure clears binding",
    );
    require_text(
        &boot,
        "setState({ loadError: info, sheetId: null, openState: 'error' });",
        "boot records error and null id",
    );
    require_text(
        &boot,
        "window.__SHEET_LOAD_ERROR = info;",
        "boot surfaces load error",
    );
    require_match(
        &sidebar_a,
        r#"if \(ctx\.inst\) \{\s*if \(typeof D\.bindSheet === \"function\"\) D\.bindSheet\(ctx\.inst, id, null\);"#,
        "loading clears loaded sheet before read",
    );
}

#[test]
fn failed_read_keeps_previous_workbook_and_shows_retry() {
    let mut app = SheetApp::new(Some(Sheet::previous()));
    app.open("target-id", Err("The workbook could not be read from storage.".to_string()));
    assert_eq!(app.sheet_id, "prev-id", "failed id must not stay bound");
    assert_eq!(
        app.loaded_sheet.as_ref().map(|s| s.id.as_str()),
        Some("prev-id")
    );
    assert!(app.load_error.is_none(), "previous workbook is still valid");
    assert_eq!(app.initial_id.as_deref(), Some("prev-id"));
    assert_eq!(
        app.grid_cells.get("A1").map(String::as_str),
        Some("keep me")
    );
    let box_info = app.error_box.as_ref().or_assert("failure rendered in window");
    assert_eq!(box_info.role, "alert");
    assert!(!box_info.message.is_empty());
    assert!(box_info.hint.contains("previous workbook is still open"));
    assert_eq!(box_info.retry_target, "target-id");
    assert_eq!(app.calls.len(), 1);
    assert!(app.calls[0].contains("target-id"));
}

#[test]
fn retry_reissues_same_failed_load() {
    let mut app = SheetApp::new(Some(Sheet::previous()));
    app.open("target-id", Err("read failure".to_string()));
    app.retry(Err("read failure".to_string()));
    assert_eq!(app.calls.len(), 2, "Retry reads the workbook again");
    assert!(app.calls[1].contains("target-id"));
    assert_eq!(app.sheet_id, "prev-id", "failed retry keeps previous workbook");
}

#[test]
fn failed_first_open_on_scratch_never_binds_failed_id() {
    let mut app = SheetApp::new(None);
    app.open("target-id", Err("The workbook could not be read from storage.".to_string()));
    assert_ne!(app.sheet_id, "target-id", "failed id must not become document");
    assert!(app.loaded_sheet.is_none(), "no workbook was opened");
    let error = app.load_error.as_ref().or_assert("window records failure");
    assert_eq!(error.requested_id, "target-id");
    assert_ne!(app.initial_id.as_deref(), Some("target-id"));
    let box_info = app.error_box.as_ref().or_assert("failure visible");
    assert!(box_info.hint.contains("Nothing was opened"));
    assert!(box_info.retry_target == "target-id");
    assert!(app.grid_cells.is_empty(), "no blank grid bound");
}

#[test]
fn boot_path_records_error_instead_of_blank_scratch_workbook() {
    let mut app = SheetApp::new(None);
    app.open(
        "current",
        Err("The workbook could not be read from storage. Nothing was changed — retry.".to_string()),
    );
    let error = app.load_error.as_ref().or_assert("boot failure surfaced");
    assert!(error.message.contains("could not be read"));
    assert_ne!(app.initial_id.as_deref(), Some("current"));
    assert_eq!(app.initial_id, None, "no workbook id bound after failed open");
}

#[test]
fn genuinely_empty_workbook_loads_as_document() {
    let mut app = SheetApp::new(None);
    app.open("empty-id", Ok(Sheet::empty()));
    assert_eq!(app.sheet_id, "empty-id");
    let loaded = app.loaded_sheet.as_ref().or_assert("empty workbook loaded");
    assert_eq!(loaded.id, "empty-id");
    assert_eq!(loaded.worksheets.len(), 1, "worksheet present even with no cells");
    assert!(app.load_error.is_none(), "empty document is not a failure");
    assert!(app.error_box.is_none(), "no failure notice shown");
}

#[test]
fn save_after_failed_read_is_refused_and_posts_no_snapshot() {
    let mut app = SheetApp::new(None);
    app.open("target-id", Err("storage unavailable".to_string()));
    assert!(app.load_error.is_some());
    assert_eq!(app.save(), None, "saveSheet aborts before reporting save");
    assert_eq!(app.save_posts(), 0, "no snapshot posted after failed load");
    assert!(app
        .toast
        .as_deref()
        .is_some_and(|text| text.contains("Not saved")));
}

#[test]
fn save_of_genuinely_empty_workbook_is_allowed() {
    let mut app = SheetApp::new(Some(Sheet::empty()));
    assert_eq!(app.save(), Some(true), "empty workbook can still be saved");
    assert_eq!(app.save_posts(), 1, "exactly one save request posted");
}
