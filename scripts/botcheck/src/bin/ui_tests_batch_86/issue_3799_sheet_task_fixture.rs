use super::support::{require_text, read};

#[derive(Clone, Debug, PartialEq)]
struct DialogState {
    open: bool,
    busy: bool,
    primary_disabled: bool,
    field_values: Vec<(String, String)>,
    error: Option<String>,
    submitted: usize,
}

fn validate_required(values: &[(String, String)]) -> Result<(), String> {
    for (name, value) in values {
        if value.trim().is_empty() {
            return Err(format!("{name} is required"));
        }
    }
    Ok(())
}

fn submit_dialog(state: &mut DialogState) -> bool {
    if state.busy || !state.open {
        return false;
    }
    match validate_required(&state.field_values) {
        Err(message) => {
            state.error = Some(message);
            state.primary_disabled = false;
            false
        }
        Ok(()) => {
            state.busy = true;
            state.primary_disabled = true;
            state.submitted += 1;
            true
        }
    }
}

#[test]
fn issue_3799_sheet_task_fixture_contract_and_dialog_state() {
    let fixture = read("botui/ui/suite/tests/lib/issue_3799_sheet_task_fixture.js");
    let style = read("botui/ui/suite/js/office-task-dialog-style.js");
    let fields = read("botui/ui/suite/js/office-task-dialog-fields.js");
    let core = read("botui/ui/suite/js/office-task-dialog.js");
    let tabs = read("botui/ui/suite/sheet/js/modules-sheet-advanced/06_tabs.js");
    let notes = read("botui/ui/suite/sheet/js/modules-sheet-advanced/19_notes.js");

    require_text(&fixture, "style: \"botui/ui/suite/js/office-task-dialog-style.js\"", "fixture loads dialog style");
    require_text(&fixture, "fields: \"botui/ui/suite/js/office-task-dialog-fields.js\"", "fixture loads dialog fields");
    require_text(&fixture, "core: \"botui/ui/suite/js/office-task-dialog.js\"", "fixture loads dialog core");
    require_text(&fixture, "tabs: \"botui/ui/suite/sheet/js/modules-sheet-advanced/06_tabs.js\"", "fixture loads tabs");
    require_text(&fixture, "notes: \"botui/ui/suite/sheet/js/modules-sheet-advanced/19_notes.js\"", "fixture loads notes");
    require_text(&fixture, "const effects = { prompts: 0, confirms: 0, alerts: 0 };", "fixture tracks generic fallback effects");
    require_text(&fixture, "sandbox.GBModal = {", "fixture installs generic fallback spy");
    require_text(&fixture, "const dialog = () => document.querySelector(\"dialog.office-task\");", "fixture queries shared shell");
    require_text(&fixture, ".office-task__field-error", "fixture reads field error");
    require_text(&fixture, ".office-task__primary", "fixture reads primary");
    require_text(&fixture, ".office-task__cancel", "fixture reads cancel");
    require_text(&fixture, ".office-task__status", "fixture reads status");
    require_text(&fixture, "resolveNote(result)", "fixture resolves note writes");
    require_text(&fixture, "rejectNote(reason)", "fixture rejects note writes");
    require_text(&fixture, "module.exports = { boot, settle, response, memoryStorage };", "fixture exports");

    require_text(&style, "window.GBOfficeTaskDialogStyle", "style module");
    require_text(&style, ".office-task__field-error", "field error style");
    require_text(&style, "min-block-size:44px", "44px touch targets");
    require_text(&fields, "window.GBOfficeTaskDialogFields", "fields module");
    require_text(&fields, ".office-task__field", "field wrapper class");
    require_text(&fields, ".office-task__field-error", "field error class");
    require_text(&fields, "aria-invalid", "field invalid marker");
    require_text(&core, "root.className = \"office-task\";", "shared dialog shell class");
    require_text(&core, "root.setAttribute(\"role\", \"dialog\");", "dialog role");
    require_text(&core, "root.setAttribute(\"aria-modal\", \"true\");", "modal attribute");
    require_text(&core, "dialog.root.setAttribute(\"aria-busy\", busy ? \"true\" : \"false\");", "aria-busy toggle");
    require_text(&core, "office-task__primary", "primary button class");
    require_text(&core, "office-task__cancel", "cancel button class");
    require_text(&core, "office-task__status", "status class");
    assert!(!core.contains("GBModal"), "shared shell does not fall back to generic GBModal");
    require_text(&tabs, "renameWorksheet: renameWorksheetClient", "tabs renderer rename");
    require_text(&notes, "/api/sheet/note", "notes adapter");

    let mut state = DialogState {
        open: true,
        busy: false,
        primary_disabled: false,
        field_values: vec![("name".to_string(), "   ".to_string())],
        error: None,
        submitted: 0,
    };
    assert!(!submit_dialog(&mut state), "blank field rejected");
    assert!(state.error.as_deref().unwrap_or("").contains("required"));
    assert_eq!(state.submitted, 0);
    state.field_values[0].1 = "Gamma".to_string();
    state.error = None;
    assert!(submit_dialog(&mut state), "valid submit starts once");
    assert!(state.busy && state.primary_disabled);
    assert_eq!(state.submitted, 1);
    assert!(!submit_dialog(&mut state), "duplicate submit is blocked while busy");
    assert_eq!(state.submitted, 1);
    state.busy = false;
    state.primary_disabled = false;
    state.field_values[0].1 = String::new();
    assert!(!submit_dialog(&mut state), "failure retains values and revalidates");
    assert_eq!(state.field_values[0].1, "");
}
