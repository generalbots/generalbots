use super::pivot_insert_workflow::{Destination, InsertOutcome, Workbook};
use super::support::{require_text, suite};
use serde_json::json;

fn pivot_source(name: &str) -> String {
    suite(&format!("sheet/js/modules-sheet-advanced/{name}"))
}

#[test]
fn pivot_preview_insert_source_contracts() {
    let commit = pivot_source("22d2_pivot_commit.js");
    for needle in [
        "function sendCommit", "/api/sheet/pivot", "preview: false", "commit: true",
        "mode: mode", "insert: mode === \"insert\"", "update: mode === \"update\"",
        "refresh: mode === \"refresh\"", "preserve_formatting: opts.preserveFormatting !== false",
        "start_cell: startCell", "overwrite: !!dest.overwrite", "source_version:",
        "mode: \"delete\"", "pivot_destination_missing", "pivot_source_missing",
        "S.saveLocalEntry", "S.removeLocalEntry", "loadFreshSheet",
        "activeWorksheetIndex", "setActiveWorksheetIndex", "if (destIndex < active) next = active - 1;",
        "destIndex === active", "function refreshEntry", "function updateEntry",
        "function deleteEntry",
    ] {
        require_text(&commit, needle, &format!("pivot commit carries {needle}"));
    }
    let saved = pivot_source("22d_pivot_saved.js");
    for needle in [
        "STORE_PREFIX = \"gb-sheet-pivots:\"", "function saveLocalEntry",
        "function removeLocalEntry", "function loadFreshSheet", "function sourceWorksheetFor",
        "function annotate", "copy.stale =",
        "destination.worksheetName = sheet.worksheets[destIndex].name;",
    ] {
        require_text(&saved, needle, &format!("pivot saved carries {needle}"));
    }
    let ui = pivot_source("22e_pivot_saved_ui.js");
    for needle in [
        "pivot-no-saved", "No saved pivots in this workbook yet.", "pivot-static-copy",
        "Static copy", "pivot-stale", "Source data changed", "data-pivot-edit",
        "data-pivot-refresh", "data-pivot-rename", "data-pivot-delete", "data-pivot-undo",
        "data-pivot-destination-summary", "data-pivot-insert", "pivot-overwrite-required",
        "var liveSource = S.sourceWorksheetFor(sheet, state.source);",
        "modal.__pivotSource.worksheet = rebound",
        "Promise.resolve().then(function () {",
        "typeof action === \"function\" ? action() : action",
    ] {
        require_text(&ui, needle, &format!("pivot saved UI carries {needle}"));
    }
    let dialog = pivot_source("22c_pivot_dialog.js");
    for needle in [
        "function runPreview", "__pivotPreviewPromise", "data-pivot-insert",
        "data-pivot-overwrite", "data-pivot-destination", "data-pivot-cancel-edit",
        "state.editingEntry", "data-pivot-saved", "data-pivot-undo",
        "if (target.closest(\"[data-pivot-insert]\") && window.SheetPivotSavedUI)",
    ] {
        require_text(&dialog, needle, &format!("pivot dialog carries {needle}"));
    }
}

#[test]
fn pivot_preview_insert_workflow_model() {
    let mut preview = Workbook::new();
    preview.run_preview();
    preview.run_preview();
    assert!(preview.requests.is_empty(), "two previews issue no save request");
    assert_eq!(preview.worksheets.len(), 1, "previews create no worksheet");
    assert!(preview.saved_labels()[0].contains("No saved pivots"));

    let mut inserted = Workbook::new();
    let config_insert = inserted.config("By Region");
    assert_eq!(inserted.insert_click(&config_insert), InsertOutcome::Committed);
    assert_eq!(inserted.requests.len(), 1);
    let request = inserted.requests[0].clone();
    assert_eq!(request.url, "/api/sheet/pivot");
    assert_eq!(request.body["mode"], json!("insert"));
    assert_eq!(request.body["preview"], json!(false));
    assert_eq!(request.body["commit"], json!(true));
    assert_eq!(request.body["destination"]["type"], json!("new"));
    assert_eq!(request.body["rows"][0], json!("Region"));
    assert_eq!(request.body["values"][0]["field"], json!("Sales"));
    assert_eq!(request.body["values"][0]["agg"], json!("SUM"));
    assert_eq!(request.body["row_fields"][0]["field_id"], json!("col:0"));
    assert_eq!(request.body["source_version"], json!(7));
    assert_eq!(inserted.worksheets.len(), 2);
    assert_eq!(inserted.active_index, 1);
    assert!(inserted.render_count > 0);
    let labels = inserted.saved_labels();
    assert!(labels.iter().any(|label| label == "By Region"));
    assert!(labels.iter().any(|label| label == "Static copy"));
    assert!(inserted.status_message.contains('2'), "success states sheet count");
    assert_eq!(inserted.entries.len(), 1);

    let mut existing = Workbook::new();
    let mut config_existing = existing.config("Existing Pivot");
    config_existing.destination = Destination {
        kind: "existing".into(),
        worksheet_index: Some(0),
        start_cell: "A1".into(),
        overwrite: false,
    };
    assert_eq!(existing.insert_click(&config_existing), InsertOutcome::Blocked);
    assert!(existing.requests.is_empty(), "overwriting blocked without confirmation");
    assert!(existing.status_error);
    config_existing.destination.overwrite = true;
    assert_eq!(existing.insert_click(&config_existing), InsertOutcome::Committed);
    assert_eq!(existing.requests.len(), 1);
    let body = &existing.requests[0].body;
    assert_eq!(body["destination"]["type"], json!("existing"));
    assert_eq!(body["destination"]["worksheet_index"], json!(0));
    assert_eq!(body["destination"]["start_cell"], json!("A1"));
    assert_eq!(body["destination"]["overwrite"], json!(true));
    assert_eq!(body["preserve_formatting"], json!(true));
    assert_eq!(existing.worksheets.len(), 1);

    let mut refresh = Workbook::new();
    let config_refresh = refresh.config("Sales by Region");
    assert_eq!(refresh.insert_click(&config_refresh), InsertOutcome::Committed);
    assert_eq!(refresh.worksheets.len(), 2);
    refresh.worksheets[0].1[3][1] = "60".to_string();
    assert!(refresh.saved_labels().iter().any(|label| label == "Source data changed"));
    let before = refresh.requests.len();
    assert_eq!(refresh.refresh_entry(0), InsertOutcome::Committed);
    assert_eq!(refresh.requests.len(), before + 1);
    let refresh_body = &refresh.requests[before].body;
    assert_eq!(refresh_body["mode"], json!("refresh"));
    assert_eq!(refresh_body["preserve_formatting"], json!(true));
    assert_eq!(refresh_body["destination"]["type"], json!("existing"));
    assert_eq!(refresh_body["destination"]["worksheet_index"], json!(1));
    assert_eq!(refresh.worksheets.len(), 2);
    assert!(!refresh.saved_labels().iter().any(|label| label == "Source data changed"));
    let (totals, grand) = refresh.region_totals();
    assert_eq!(grand, 100.0);
    assert_eq!(totals.get("East").copied().unwrap_or(0.0), 20.0);
    assert_eq!(totals.get("West").copied().unwrap_or(0.0), 80.0);

    let mut edit = Workbook::new();
    let config_edit = edit.config("By Region");
    assert_eq!(edit.insert_click(&config_edit), InsertOutcome::Committed);
    edit.begin_edit(0);
    let editing = edit.editing.clone();
    assert!(editing.is_some(), "edit dialog bound to saved definition");
    let before = edit.requests.len();
    edit.set_name("By Region Revised");
    let mut update_config = edit.config("By Region Revised");
    update_config.destination = Destination {
        kind: "existing".into(),
        worksheet_index: Some(1),
        start_cell: "A1".into(),
        overwrite: true,
    };
    assert_eq!(edit.insert_click(&update_config), InsertOutcome::Committed);
    assert_eq!(edit.requests.len(), before + 1);
    let update_body = &edit.requests[before].body;
    assert_eq!(update_body["mode"], json!("update"));
    assert!(update_body["pivot_id"].as_str().map(|id| !id.is_empty()).unwrap_or(false));
    assert_eq!(update_body["destination"]["type"], json!("existing"));
    assert_eq!(edit.worksheets.len(), 2);
    assert!(edit.saved_labels().iter().any(|label| label == "By Region Revised"));

    let mut retry = Workbook::new();
    let config_retry = retry.config("Retry Pivot");
    retry.fail_next = true;
    assert_eq!(retry.insert_click(&config_retry), InsertOutcome::Failed);
    assert_eq!(retry.requests.len(), 1);
    assert_eq!(retry.worksheets.len(), 1, "failed save adds no phantom tab");
    assert!(retry.entries.is_empty(), "failed save stores no fake definition");
    assert!(retry.status_error);
    retry.defer_next = true;
    assert_eq!(retry.insert_click(&config_retry), InsertOutcome::Pending);
    assert_eq!(retry.insert_click(&config_retry), InsertOutcome::Ignored);
    assert_eq!(retry.requests.len(), 2, "rapid second click ignored while saving");
    assert_eq!(retry.deferred_bodies.len(), 1);
    assert_eq!(retry.resolve_deferred(), InsertOutcome::Committed);
    assert_eq!(retry.worksheets.len(), 2, "successful retry creates exactly one tab");
    assert_eq!(retry.entries.len(), 1);
    assert!(!retry.status_error);

    let mut deleted = Workbook::new();
    let config_delete = deleted.config("Deletable");
    assert_eq!(deleted.insert_click(&config_delete), InsertOutcome::Committed);
    assert_eq!(deleted.worksheets.len(), 2);
    let before = deleted.requests.len();
    assert_eq!(deleted.delete_entry(0), InsertOutcome::Committed);
    assert_eq!(deleted.requests[before].body["mode"], json!("delete"));
    assert_eq!(deleted.worksheets.len(), 1);
    assert!(deleted.entries.is_empty());
    assert!(deleted.deleted.is_some(), "Undo offered");
    assert!(deleted.undo_delete());
    assert_eq!(deleted.worksheets.len(), 2, "Undo restores pivot tab");
    assert_eq!(deleted.entries.len(), 1, "Undo restores saved definition");
}
