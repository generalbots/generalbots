//! Port of `botui/ui/suite/tests/issue_3794_sheet_rename_note_dialogs_offline.js`.

use super::support::{read_suite, require_match, require_text};

include!("issue_3794_model.rs");

#[test]
fn rename_opens_prefilled_and_applies_once_after_success() {
    let mut state = RenameState::new();
    state.open_rename(0);
    let prompt = match state.prompt.clone() {
        Some(value) => value,
        None => {
            assert!(false, "prompt open");
            return;
        }
    };
    assert_eq!(prompt.prefill, "Alpha");
    assert_eq!(prompt.title, "Rename worksheet");
    assert_eq!(prompt.message, "New worksheet name:");
    assert_eq!(state.renames.len(), 0);
    state.accept_rename("Alpha");
    assert_eq!(state.renames.len(), 0);
    state.open_rename(0);
    state.accept_rename(" Gamma ");
    assert_eq!(state.renames.len(), 1);
    assert_eq!(state.renames[0].index, 0);
    assert_eq!(state.renames[0].name, "Gamma");
    assert_eq!(state.renames[0].workbook_id, "wb-3794");
    assert_eq!(state.names[0], "Alpha");
    state.resolve_rename(true, false);
    assert_eq!(state.names[0], "Gamma");
    assert_eq!(state.renders, 1);
    state.open_rename(0);
    assert_eq!(state.prompt.clone().map(|item| item.prefill), Some("Gamma".to_string()));
    state.cancel_prompt();
    assert_eq!(state.renames.len(), 1);
}

#[test]
fn rename_cancel_blank_duplicate_and_missing_shared_dialog() {
    let mut state = RenameState::new();
    state.open_rename(0);
    state.cancel_prompt();
    assert_eq!(state.renames.len(), 0);
    assert_eq!(state.names[0], "Alpha");
    state.open_rename(0);
    state.accept_rename("   ");
    assert_eq!(state.renames.len(), 0);
    assert!(state.prompt.is_none());
    assert_eq!(state.names[0], "Alpha");
    state.open_rename(0);
    state.accept_rename("Beta");
    assert_eq!(state.renames.len(), 0);
    assert!(state
        .alert
        .clone()
        .unwrap_or_default()
        .contains("already exists"));
    state.alert = None;
    assert_eq!(state.names[0], "Alpha");
    state.shared_dialog = false;
    state.open_rename(0);
    assert_eq!(state.renames.len(), 0);
    assert_eq!(state.native_prompts, 0);
}

#[test]
fn rename_http_failure_keeps_name_and_retry_succeeds() {
    let mut state = RenameState::new();
    state.open_rename(0);
    state.accept_rename("Gamma");
    assert_eq!(state.renames.len(), 1);
    state.resolve_rename(false, false);
    assert_eq!(state.names[0], "Alpha");
    assert!(state
        .alert
        .clone()
        .unwrap_or_default()
        .contains("could not be renamed"));
    state.alert = None;
    state.open_rename(0);
    state.accept_rename("Gamma");
    assert_eq!(state.renames.len(), 2);
    state.resolve_rename(true, false);
    assert_eq!(state.names[0], "Gamma");
}

#[test]
fn add_note_persists_to_grid_and_worksheet_after_success() {
    let mut state = NoteState::new();
    state.seed(0, 0, "x", None);
    state.open_add_note(0, 0);
    let prompt = match state.prompt.clone() {
        Some(value) => value,
        None => {
            assert!(false, "note prompt open");
            return;
        }
    };
    assert_eq!(prompt.prefill, "");
    assert_eq!(prompt.title, "Note on A1");
    assert_eq!(state.requests.len(), 0);
    state.accept_note(" Note ");
    assert_eq!(state.requests.len(), 1);
    let sent = &state.requests[0];
    assert_eq!(sent.sheet_id, "wb-3794");
    assert_eq!(sent.worksheet_index, 0);
    assert_eq!(sent.row, 0);
    assert_eq!(sent.col, 0);
    assert_eq!(sent.note, "Note");
    assert_eq!(state.grid_cell(0, 0).map(|cell| cell.note.as_str()), Some(""));
    state.resolve_note(true, false);
    let cell = match state.grid_cell(0, 0) {
        Some(value) => value,
        None => {
            assert!(false, "grid cell");
            return;
        }
    };
    assert_eq!(cell.note, "Note");
    assert!(cell.has_comment);
    let ws = match state.worksheet_cell(0, 0, 0) {
        Some(value) => value,
        None => {
            assert!(false, "worksheet cell");
            return;
        }
    };
    assert_eq!(ws.note, "Note");
    assert!(state.renders > 0);
    state.open_add_note(0, 0);
    assert_eq!(state.prompt.clone().map(|item| item.prefill), Some("Note".to_string()));
    state.cancel_prompt();
    assert_eq!(state.requests.len(), 1);
}

#[test]
fn http_500_and_offline_note_writes_preserve_previous_note() {
    let mut state = NoteState::new();
    state.seed(0, 0, "x", Some("Old"));
    state.open_add_note(0, 0);
    state.accept_note("Draft");
    state.resolve_note(false, false);
    assert_eq!(state.grid_cell(0, 0).map(|cell| cell.note.as_str()), Some("Old"));
    assert_eq!(
        state.worksheet_cell(0, 0, 0).map(|cell| cell.note.as_str()),
        Some("Old")
    );
    assert!(state.notice.is_some());
    state.notice = None;

    state.open_add_note(0, 0);
    state.accept_note("Draft");
    state.resolve_note(false, true);
    assert_eq!(state.grid_cell(0, 0).map(|cell| cell.note.as_str()), Some("Old"));
    assert!(state
        .notice
        .clone()
        .unwrap_or_default()
        .to_lowercase()
        .contains("offline"));
    state.notice = None;

    state.request_clear_note(0, 0);
    assert_eq!(state.requests.len(), 3);
    state.resolve_note(false, false);
    assert_eq!(state.grid_cell(0, 0).map(|cell| cell.note.as_str()), Some("Old"));
    assert_eq!(
        state.worksheet_cell(0, 0, 0).map(|cell| cell.note.as_str()),
        Some("Old")
    );
    assert!(state.notice.is_some());
}

#[test]
fn blank_note_and_worksheet_switches_never_cross_windows() {
    let mut state = NoteState::new();
    state.seed(0, 0, "x", None);
    state.open_add_note(0, 0);
    state.accept_note("   ");
    assert_eq!(state.requests.len(), 0);
    assert_eq!(state.grid_cell(0, 0).map(|cell| cell.note.as_str()), Some(""));

    state.open_add_note(0, 0);
    state.active = 1;
    state.accept_note("Entry");
    assert_eq!(state.requests.len(), 0);
    assert_eq!(state.grid_cell(0, 0).map(|cell| cell.note.as_str()), Some(""));

    state.active = 0;
    state.open_add_note(0, 0);
    state.accept_note("Cross");
    assert_eq!(state.requests.len(), 1);
    assert_eq!(state.requests[0].worksheet_index, 0);
    state.active = 1;
    state.resolve_note(true, false);
    assert_eq!(state.grid_cell(0, 0).map(|cell| cell.note.as_str()), Some(""));
    assert_eq!(
        state.worksheet_cell(0, 0, 0).map(|cell| cell.note.as_str()),
        Some("Cross")
    );
    assert!(state.worksheet_cell(1, 0, 0).is_none());
}

#[test]
fn rename_adapter_distinguishes_success_http_error_and_offline() {
    let failure = rename_adapter(false, 503, "{\"error\":\"storage unavailable\"}", "Gamma");
    assert!(!failure.ok);
    assert_eq!(failure.status, 503);
    assert_eq!(failure.error, "storage unavailable");
    let success = rename_adapter(true, 200, "{\"success\":true}", "Gamma");
    assert!(success.ok);
    assert_eq!(success.name, "Gamma");
    assert_eq!(success.status, 200);
    let offline = RenameAdapterResult {
        ok: false,
        status: 0,
        error: "offline".to_string(),
        name: String::new(),
        offline: true,
    };
    assert!(!offline.ok);
    assert!(offline.offline);
}

#[test]
fn shipped_tabs_notes_and_rename_adapter_contract_matches() {
    let tabs = read_suite("sheet/js/modules-sheet-advanced/06_tabs.js");
    require_text(&tabs, "async function renameWorksheetClient(i)", "async rename");
    require_text(&tabs, "const raw = await askName(", "await prompt");
    require_text(&tabs, "const next = String(raw).trim();", "trim resolved value");
    require_text(&tabs, "if (next === oldName) return;", "unchanged name no-op");
    require_text(&tabs, "function worksheetNameProblem(target, value)", "shared validation");
    require_text(&tabs, "A worksheet named “{name}” already exists.", "duplicate copy");
    require_text(&tabs, "if (window.GBModal && typeof window.GBModal.prompt === \"function\")", "themed prompt");
    require_text(&tabs, "const result = await api().renameWorksheet(target.index, next, target.instance);", "rename call");
    require_text(&tabs, "target.worksheet.name = next;", "apply after success");
    require_text(&tabs, "You are offline. The worksheet was not renamed.", "offline rename copy");
    require_text(&tabs, "The worksheet could not be renamed. Try again.", "rename failure copy");
    require_text(&tabs, "let renameInFlight = null;", "single rename gate");

    let notes = read_suite("sheet/js/modules-sheet-advanced/19_notes.js");
    require_text(&notes, "function saveNote(target, note)", "note adapter");
    require_text(&notes, "fetch(\"/api/sheet/note\", {", "note endpoint");
    require_text(&notes, "sheet_id: target.id,", "note sheet id");
    require_text(&notes, "worksheet_index: target.index,", "note worksheet index");
    require_text(&notes, "note: note,", "note text");
    require_text(&notes, "if (!r || r.ok === false)", "HTTP failure checked");
    require_text(&notes, "return Promise.resolve({ ok: false, offline: true, status: 0", "offline checked");
    require_text(&notes, "if (!next) {", "blank note rejected");
    require_text(&notes, "if (!isCurrentTarget(target)) return;", "worksheet switch guard");
    require_text(&notes, "applyLocalNote(target, next);", "apply after success");
    require_text(&notes, "d.has_comment = !!note;", "comment marker");
    require_text(&notes, "The note could not be saved. Try again.", "note failure copy");
    require_text(&notes, "You are offline. The note was not saved.", "offline note copy");
    require_text(&notes, "const result = await saveNote(target, \"\");", "clear note request");

    let api = read_suite("sheet/js/constants/05_sheet_api.js");
    require_text(&api, "/api/sheet/worksheets/rename", "rename endpoint");
    require_text(&api, "body: JSON.stringify({ id: sheetIdFor(ctx), index: index, name: name })", "rename payload");
    require_text(
        &api,
        "if (r.ok) return { ok: true, status: r.status, name: name, text: text, body: body };",
        "rename success shape",
    );
    require_text(&api, "return { ok: false, status: r.status, error: error, text: text };", "rename error shape");
    require_match(&api, r"offline: true, status: 0", "rename offline shape");
}
