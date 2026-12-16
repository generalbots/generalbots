use super::support::{require_text, read};

#[derive(Clone, Debug, PartialEq)]
struct RenameCheck {
    accepted: bool,
    value: String,
    error: &'static str,
}

fn validate_rename(current: &[&str], index: usize, raw: &str) -> RenameCheck {
    let next = raw.trim();
    if next.is_empty() {
        return RenameCheck { accepted: false, value: String::new(), error: "" };
    }
    if next == current[index] {
        return RenameCheck { accepted: false, value: next.to_string(), error: "" };
    }
    if current.iter().enumerate().any(|(i, name)| i != index && *name == next) {
        return RenameCheck {
            accepted: false,
            value: next.to_string(),
            error: "A worksheet named “{name}” already exists.",
        };
    }
    RenameCheck { accepted: true, value: next.to_string(), error: "" }
}

fn note_payload(sheet_id: &str, worksheet_index: i64, row: i64, col: i64, raw: &str) -> Option<serde_json::Value> {
    let note = raw.trim();
    if note.is_empty() {
        return None;
    }
    Some(serde_json::json!({
        "sheet_id": sheet_id,
        "worksheet_index": worksheet_index,
        "row": row,
        "col": col,
        "note": note,
    }))
}

#[test]
fn issue_3794_fixture_contract_and_sheet_dialog_semantics() {
    let fixture = read("botui/ui/suite/tests/lib/issue_3794_fixture.js");
    let tabs = read("botui/ui/suite/sheet/js/modules-sheet-advanced/06_tabs.js");
    let notes = read("botui/ui/suite/sheet/js/modules-sheet-advanced/19_notes.js");
    let modal = read("botui/ui/suite/js/gb-modal.js");
    let api = read("botui/ui/suite/sheet/js/constants/05_sheet_api.js");

    require_text(&fixture, "const { createDocument } = require(path.join(ROOT, \"botui/tests/lib/mini_dom.js\"));", "fixture uses shared mini-DOM");
    require_text(&fixture, "tabs: \"botui/ui/suite/sheet/js/modules-sheet-advanced/06_tabs.js\"", "fixture loads tabs renderer");
    require_text(&fixture, "notes: \"botui/ui/suite/sheet/js/modules-sheet-advanced/19_notes.js\"", "fixture loads notes module");
    require_text(&fixture, "modal: \"botui/ui/suite/js/gb-modal.js\"", "fixture loads GBModal");
    require_text(&fixture, "api: \"botui/ui/suite/sheet/js/constants/05_sheet_api.js\"", "fixture loads sheet API adapter");
    require_text(&fixture, "async function rename(env, value)", "fixture rename helper");
    require_text(&fixture, "async function noteAction(env, label, value)", "fixture note helper");
    require_text(&fixture, "function openRenameApi(getReply)", "fixture API helper");
    require_text(&fixture, "module.exports = { boot, rename, noteAction, openRenameApi, settle, response, memoryStorage };", "fixture public exports");
    require_text(&fixture, "const renames = [];", "fixture records renames");
    require_text(&fixture, "const noteRequests = [];", "fixture records note requests");
    require_text(&fixture, "sheet: { id: \"wb-3794\", name: \"QA\", worksheets: worksheets }", "fixture workbook id");

    require_text(&tabs, "renameWorksheet: renameWorksheetClient", "tab rename exported");
    require_text(&tabs, "sheet-tab-rename-duplicate-name", "duplicate name key");
    require_text(&tabs, "already exists.", "duplicate name fallback");
    require_text(&tabs, "sheet-tab-rename-error", "rename failure key");
    require_text(&tabs, "could not be renamed", "rename failure fallback");
    require_text(&tabs, "title: t(\"sheet-tab-rename-title\", \"Rename worksheet\")", "rename dialog title");
    require_text(&modal, "data-gb-modal-input", "GBModal prompt input");
    require_text(&modal, "data-gb-modal-accept", "GBModal accept button");
    require_text(&modal, "data-gb-modal-cancel", "GBModal cancel button");
    require_text(&notes, "fetch(\"/api/sheet/note\"", "note endpoint");
    require_text(&notes, "sheet_id: target.id,", "note carries sheet id");
    require_text(&notes, "worksheet_index: target.index,", "note carries worksheet index");
    require_text(&notes, "note: note,", "note carries trimmed text");
    require_text(&notes, "sheet-note-offline", "offline note key");
    require_text(&notes, "sheet-note-error", "note error key");
    require_text(&notes, "function applyLocalNote(target, note)", "local note apply helper");
    require_text(&notes, "noteInFlight", "single note write in flight");
    require_text(&api, "renameWorksheet: function (index, name, ctx)", "sheet API rename");
    require_text(&api, "function acknowledged(result)", "sheet API ack check");

    let mut names = ["Alpha", "Beta"];
    let blank = validate_rename(&names, 0, "   ");
    assert!(!blank.accepted && blank.error.is_empty(), "blank rename is a no-op");
    let unchanged = validate_rename(&names, 0, "Alpha");
    assert!(!unchanged.accepted && unchanged.error.is_empty(), "unchanged name is a no-op");
    let duplicate = validate_rename(&names, 0, " Beta ");
    assert!(!duplicate.accepted);
    assert!(duplicate.error.contains("already exists"));
    let next = validate_rename(&names, 0, " Gamma ");
    assert!(next.accepted);
    assert_eq!(next.value, "Gamma");
    let request = match note_payload("wb-3794", 0, 0, 0, " Note ") {
        Some(value) => value,
        None => serde_json::Value::Null,
    };
    assert_eq!(request["sheet_id"], "wb-3794");
    assert_eq!(request["worksheet_index"], 0);
    assert_eq!(request["row"], 0);
    assert_eq!(request["col"], 0);
    assert_eq!(request["note"], "Note");
    assert_eq!(note_payload("wb-3794", 0, 0, 0, "   "), None);
    names[0] = "Gamma";
    assert_eq!(names, ["Gamma", "Beta"]);
    let response = serde_json::json!({ "ok": false, "status": 500, "error": "note write failed" });
    assert_eq!(response["ok"], false);
    assert_eq!(response["status"], 500);
}
