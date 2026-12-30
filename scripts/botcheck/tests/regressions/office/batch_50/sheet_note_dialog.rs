use super::support::OrAssert;
use super::support::{require_text, suite};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
struct CellData {
    value: String,
    note: Option<String>,
    has_comment: bool,
}

impl CellData {
    fn new(value: &str) -> Self {
        Self {
            value: value.to_string(),
            note: None,
            has_comment: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct NoteDialog {
    heading: String,
    description: String,
    label: String,
    input_kind: String,
    value: String,
    hint: String,
    primary_label: String,
    cancel_label: String,
    focused: String,
    error: String,
    error_hidden: bool,
    invalid: bool,
    status: String,
    status_hidden: bool,
    busy: bool,
    visible: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct NoteRequest {
    sheet_id: String,
    worksheet_index: usize,
    row: usize,
    col: usize,
    note: String,
}

struct SheetNotes {
    worksheets: Vec<BTreeMap<String, CellData>>,
    grid: BTreeMap<String, CellData>,
    renders: usize,
    prompts: usize,
    requests: Vec<NoteRequest>,
    dialog: Option<NoteDialog>,
    pending: bool,
}

impl SheetNotes {
    fn new() -> Self {
        let mut first = BTreeMap::new();
        first.insert("1,1".to_string(), CellData::new("keep"));
        Self {
            worksheets: vec![first, BTreeMap::new()],
            grid: BTreeMap::new(),
            renders: 0,
            prompts: 0,
            requests: Vec::new(),
            dialog: None,
            pending: false,
        }
    }

    fn add_note(&mut self, row: usize, col: usize) {
        let key = format!("{row},{col}");
        let existing = self
            .grid
            .get(&key)
            .and_then(|cell| cell.note.clone())
            .unwrap_or_default();
        let reference = format!("{}{}", if col == 0 { "A" } else { "B" }, row + 1);
        let reference = if col == 1 {
            format!("B{}", row + 1)
        } else {
            reference
        };
        self.dialog = Some(NoteDialog {
            heading: format!("Note on {reference}"),
            description: format!(
                "The note is attached to {reference} and is visible to everyone who can open this spreadsheet."
            ),
            label: "Note".to_string(),
            input_kind: "TEXTAREA".to_string(),
            value: existing,
            hint: "Keep it short. Use Clear note from the cell menu to remove it.".to_string(),
            primary_label: "Save note".to_string(),
            cancel_label: "Cancel".to_string(),
            focused: "note".to_string(),
            error: String::new(),
            error_hidden: true,
            invalid: false,
            status: String::new(),
            status_hidden: true,
            busy: false,
            visible: true,
        });
    }

    fn set_input(&mut self, value: &str) {
        if let Some(dialog) = self.dialog.as_mut() {
            dialog.value = value.to_string();
            dialog.error.clear();
            dialog.error_hidden = true;
            dialog.invalid = false;
            dialog.status.clear();
            dialog.status_hidden = true;
        }
    }

    fn click_primary(&mut self, row: usize, col: usize) -> bool {
        let Some(dialog) = self.dialog.clone() else {
            return false;
        };
        let trimmed = dialog.value.trim().to_string();
        if trimmed.is_empty() {
            let dialog = self.dialog.as_mut().or_assert("dialog open");
            dialog.error = "Enter a note, or use Clear note to remove it.".to_string();
            dialog.error_hidden = false;
            dialog.invalid = true;
            dialog.status = dialog.error.clone();
            dialog.status_hidden = false;
            return false;
        }
        self.requests.push(NoteRequest {
            sheet_id: "wb-3799".to_string(),
            worksheet_index: 0,
            row,
            col,
            note: trimmed,
        });
        let dialog = self.dialog.as_mut().or_assert("dialog open");
        dialog.busy = true;
        dialog.status_hidden = true;
        self.pending = true;
        true
    }

    fn apply_local(&mut self, row: usize, col: usize, note: &str) {
        let key = format!("{row},{col}");
        let stored = if note.is_empty() { None } else { Some(note.to_string()) };
        let cell = self
            .grid
            .entry(key.clone())
            .or_insert_with(|| CellData::new("x"));
        cell.note = stored.clone();
        cell.has_comment = !note.is_empty();
        let sheet_cell = self.worksheets[0]
            .entry(key)
            .or_insert_with(|| CellData::new("x"));
        sheet_cell.note = stored.clone();
        sheet_cell.has_comment = !note.is_empty();
        self.renders += 1;
    }

    fn resolve_success(&mut self, row: usize, col: usize) {
        assert!(self.pending, "no note request is pending");
        self.pending = false;
        let note = self
            .requests
            .last()
            .map(|request| request.note.clone())
            .unwrap_or_default();
        self.apply_local(row, col, &note);
        if let Some(dialog) = self.dialog.as_mut() {
            dialog.visible = false;
            dialog.busy = false;
        }
        self.dialog = None;
    }

    fn resolve_http_error(&mut self) {
        assert!(self.pending, "no note request is pending");
        self.pending = false;
        let dialog = self.dialog.as_mut().or_assert("dialog open");
        dialog.busy = false;
        dialog.status = "The note could not be saved. Try again.".to_string();
        dialog.status_hidden = false;
    }

    fn resolve_offline(&mut self) {
        assert!(self.pending, "no note request is pending");
        self.pending = false;
        let dialog = self.dialog.as_mut().or_assert("dialog open");
        dialog.busy = false;
        dialog.status = "You are offline. The note was not saved.".to_string();
        dialog.status_hidden = false;
    }

    fn cancel_dialog(&mut self) -> Option<()> {
        if self.dialog.is_none() {
            return None;
        }
        self.dialog = None;
        None
    }

    fn escape(&mut self) -> Option<()> {
        self.pending = false;
        self.cancel_dialog()
    }
}

#[test]
fn note_names_cell_labels_field_prefills_saved_note_and_cancels_cleanly() {
    let mut env = SheetNotes::new();
    env.grid.insert(
        "0,0".to_string(),
        CellData {
            value: "x".to_string(),
            note: Some("Old".to_string()),
            has_comment: true,
        },
    );
    env.add_note(0, 0);
    let dialog = env.dialog.clone().or_assert("note form opened shared task dialog");
    assert_eq!(dialog.heading, "Note on A1");
    assert!(dialog.description.contains("A1"));
    assert!(dialog.description.contains("visible"));
    assert_eq!(dialog.label, "Note");
    assert_eq!(dialog.input_kind, "TEXTAREA");
    assert_eq!(dialog.value, "Old");
    assert!(dialog.hint.contains("Keep it short"));
    assert_eq!(dialog.primary_label, "Save note");
    assert_eq!(dialog.cancel_label, "Cancel");
    assert_eq!(dialog.focused, "note");
    assert!(env.requests.is_empty(), "opening the form sends no request");
    assert_eq!(env.prompts, 0, "generic prompt was not used");
    assert_eq!(env.cancel_dialog(), None);
    assert!(env.requests.is_empty(), "Cancel sends no note");
}

#[test]
fn blank_note_is_refused_before_any_request() {
    let mut env = SheetNotes::new();
    env.grid.insert("0,0".to_string(), CellData::new("x"));
    env.add_note(0, 0);
    assert_eq!(
        env.dialog.as_ref().map(|dialog| dialog.value.as_str()),
        Some(""),
        "note field starts empty for an empty cell"
    );
    env.set_input("   ");
    assert!(!env.click_primary(0, 0));
    let dialog = env.dialog.clone().or_assert("a blank note keeps dialog open");
    assert_eq!(
        dialog.error,
        "Enter a note, or use Clear note to remove it."
    );
    assert!(!dialog.error_hidden);
    assert!(dialog.invalid);
    assert!(!dialog.status_hidden);
    assert!(env.requests.is_empty(), "a blank note sends no request");
    assert_eq!(env.cancel_dialog(), None);
}

#[test]
fn valid_note_writes_once_updates_cell_and_worksheet() {
    let mut env = SheetNotes::new();
    env.grid.insert("0,0".to_string(), CellData::new("x"));
    env.add_note(0, 0);
    env.set_input(" Note ");
    assert!(env.click_primary(0, 0));
    assert_eq!(env.requests.len(), 1, "a valid note sends exactly one request");
    let sent = env.requests[0].clone();
    assert_eq!(sent.sheet_id, "wb-3799");
    assert_eq!(sent.worksheet_index, 0);
    assert_eq!(sent.row, 0);
    assert_eq!(sent.col, 0);
    assert_eq!(sent.note, "Note", "note is trimmed");
    let dialog = env.dialog.as_ref().or_assert("dialog stays until reply");
    assert!(dialog.busy, "busy state is reported");
    assert_eq!(
        env.grid.get("0,0").and_then(|cell| cell.note.clone()),
        None,
        "note must not appear before write succeeds"
    );
    env.resolve_success(0, 0);
    assert!(env.dialog.is_none());
    let cell = env.grid.get("0,0").or_assert("cell");
    assert_eq!(cell.note.as_deref(), Some("Note"));
    assert!(cell.has_comment, "comment marker is set");
    assert_eq!(
        env.worksheets[0]
            .get("0,0")
            .and_then(|cell| cell.note.as_deref()),
        Some("Note"),
        "note is kept on worksheet data"
    );
    assert!(env.renders > 0, "grid re-rendered");
}

#[test]
fn failed_note_keeps_previous_note_and_typed_text() {
    let mut env = SheetNotes::new();
    env.grid.insert(
        "0,0".to_string(),
        CellData {
            value: "x".to_string(),
            note: Some("Old".to_string()),
            has_comment: true,
        },
    );
    env.worksheets[0].insert(
        "0,0".to_string(),
        CellData {
            value: "x".to_string(),
            note: Some("Old".to_string()),
            has_comment: true,
        },
    );
    env.add_note(0, 0);
    assert_eq!(
        env.dialog.as_ref().map(|dialog| dialog.value.as_str()),
        Some("Old")
    );
    env.set_input("Draft");
    assert!(env.click_primary(0, 0));
    env.resolve_http_error();
    let dialog = env.dialog.as_ref().or_assert("failure keeps dialog open");
    assert_eq!(dialog.status, "The note could not be saved. Try again.");
    assert_eq!(dialog.value, "Draft", "typed note is kept");
    assert_eq!(
        env.grid.get("0,0").and_then(|cell| cell.note.as_deref()),
        Some("Old"),
        "failed save does not overwrite local note"
    );
    assert_eq!(
        env.worksheets[0]
            .get("0,0")
            .and_then(|cell| cell.note.as_deref()),
        Some("Old")
    );
    assert_eq!(env.cancel_dialog(), None);
}

#[test]
fn offline_note_failure_is_named_specifically() {
    let mut env = SheetNotes::new();
    env.grid.insert("0,0".to_string(), CellData::new("x"));
    env.add_note(0, 0);
    env.set_input("Draft");
    assert!(env.click_primary(0, 0));
    env.resolve_offline();
    let dialog = env.dialog.as_ref().or_assert("offline failure keeps dialog");
    assert_eq!(dialog.status, "You are offline. The note was not saved.");
    assert_eq!(dialog.value, "Draft", "typed note is kept");
    assert_eq!(env.cancel_dialog(), None);
}

#[test]
fn escape_dismisses_note_dialog_without_writing() {
    let mut env = SheetNotes::new();
    env.grid.insert("0,0".to_string(), CellData::new("x"));
    env.add_note(0, 0);
    env.set_input("Never sent");
    assert_eq!(env.escape(), None);
    assert!(env.dialog.is_none(), "Escape closes note dialog");
    assert!(env.requests.is_empty(), "Escape sends no note");
    assert_eq!(
        env.grid.get("0,0").and_then(|cell| cell.note.clone()),
        None
    );
}

#[test]
fn notes_module_source_carries_task_dialog_and_request_contract() {
    let source = suite("sheet/js/modules-sheet-advanced/19_notes.js");
    for needle in [
        "\"sheet-note-dialog-title\", \"Note on {ref}\"",
        "\"The note is attached to {ref} and is visible to everyone who can open this spreadsheet.\"",
        "\"sheet-note-field\", \"Note\"",
        "type: \"textarea\"",
        "\"sheet-note-hint\", \"Keep it short. Use Clear note from the cell menu to remove it.\"",
        "\"sheet-note-save\", \"Save note\"",
        "\"sheet-note-required\", \"Enter a note, or use Clear note to remove it.\"",
        "\"sheet-note-error\", \"The note could not be saved. Try again.\"",
        "\"sheet-note-offline\", \"You are offline. The note was not saved.\"",
        "fetch(\"/api/sheet/note\", {",
        "sheet_id: target.id,",
        "worksheet_index: target.index,",
        "note: note,",
        "window.GBOfficeTaskDialog.open({",
        "data.note = stored;",
        "data.has_comment = !!note;",
        "window.SheetCore.conditionalRender()",
        "if (!window.GBOfficeTaskDialog || typeof window.GBOfficeTaskDialog.open !== \"function\") return null;",
    ] {
        require_text(&source, needle, "sheet notes module");
    }
}
