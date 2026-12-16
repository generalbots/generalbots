use super::pivot_binding_fixture::{PivotApp, without};
use super::support::{read, require_file, require_text, suite};

fn shipped_contracts() {
    require_file("botui/ui/suite/sheet/js/modules-sheet-advanced/22_panels.js");
    let panels = suite("sheet/js/modules-sheet-advanced/22_panels.js");
    require_text(&panels, "function pivotContext()", "pivot source snapshot");
    require_text(&panels, "window.SheetCore && typeof window.SheetCore.wsIndex === \"function\"", "core tab fallback");
    require_text(&panels, "if (!(index >= 0)) index = null;", "unknown tab is never zero");
    require_text(&panels, "modal.__pivotSource = source;", "dialog binds source at open");
    require_text(&panels, "if (!source.sheet || !source.worksheet) {", "open refuses without a source");
    require_text(&panels, "Load a spreadsheet first.", "open refusal notice");
    require_text(&panels, "if (!source || pivotContextStale(modal)) {", "submit rejects stale source");
    require_text(&panels, "This pivot belongs to another worksheet.", "stale message");
    require_text(&panels, "var source = modal.__pivotSource;", "submit uses bound source");
    require_text(&panels, "worksheet_index: source.worksheetIndex,", "request carries bound index");
    require_text(&panels, "worksheet_name: source.worksheetName,", "request carries bound name");
    require_text(&panels, "postJson(\"/api/sheet/pivot\", body)", "posts to pivot endpoint");
    let server = read("botserver/crates/botsheet/src/handlers/pivot/mod.rs");
    require_text(&server, "fn resolve_worksheet", "server resolves worksheet explicitly");
    require_text(
        &server,
        "worksheet_index is required when the workbook has more than one worksheet",
        "server requires selector for multi-sheet workbooks",
    );
    require_text(&server, "pivot_source_changed", "server rejects renamed source");
    require_text(&server, "req.worksheet_index", "server reads requested index");
    require_text(&server, "req.worksheet_name", "server reads requested name");
}

#[test]
fn issue_3788_pivot_opened_on_actual_reads_actual_not_plan() {
    shipped_contracts();
    let mut app = PivotApp::boot();
    assert!(app.open(), "pivot dialog opened");
    assert!(
        app.source_label.contains("Actual"),
        "source label names Actual: {}",
        app.source_label
    );
    app.submit();
    assert_eq!(app.requests.len(), 1, "one pivot request was issued");
    let request = &app.requests[0];
    assert_eq!(request.url, "/api/sheet/pivot", "posts to the pivot endpoint");
    assert_eq!(request.body.sheet_id, "book-budget", "request carries workbook id");
    assert_eq!(request.body.worksheet_index, 1, "request carries worksheet_index 1");
    assert_eq!(request.body.worksheet_name, "Actual", "request carries source name");
    assert_eq!(request.body.source_range, "A1:C4", "request keeps typed range");
    assert_eq!(request.body.rows, vec!["Category".to_string()], "request keeps row field");
    assert_eq!(request.body.cols, vec!["Region".to_string()], "request keeps column field");
    assert_eq!(request.body.values.len(), 1, "request carries one value measure");
    assert_eq!(request.body.values[0].field, "Amount", "request keeps value field");
    assert_eq!(request.body.values[0].agg, "SUM", "request keeps aggregation");
    app.resolve_next();
    assert!(app.result_text.contains("600"), "renders Actual's 600: {}", app.result_text);
    assert!(
        !without(&app.result_text, "600").contains("60"),
        "does not render Plan's 60: {}",
        app.result_text
    );
}

#[test]
fn issue_3788_switching_back_to_plan_cannot_retarget_in_flight_pivot() {
    shipped_contracts();
    let mut app = PivotApp::boot();
    assert!(app.open(), "pivot dialog opened");
    app.submit();
    app.set_active(0);
    app.resolve_next();
    assert_eq!(app.requests.len(), 1, "still one request");
    assert_eq!(
        app.requests[0].body.worksheet_index, 1,
        "request stayed on Actual"
    );
    assert!(app.result_text.contains("600"), "in-flight result shows Actual's 600");
    assert!(
        !without(&app.result_text, "600").contains("60"),
        "Plan's 60 did not leak in: {}",
        app.result_text
    );
}

#[test]
fn issue_3788_dialog_opened_on_plan_binds_index_zero() {
    shipped_contracts();
    let mut app = PivotApp::boot();
    app.set_active(0);
    assert!(app.open(), "pivot dialog opened");
    assert!(app.source_label.contains("Plan"), "source label names Plan");
    app.submit();
    assert_eq!(
        app.requests[0].body.worksheet_index, 0,
        "binds index 0 when Plan is active"
    );
    app.resolve_next();
    assert!(app.result_text.contains("60"), "renders Plan's 60");
    assert!(!app.result_text.contains("600"), "Actual's 600 is not shown");
}

#[test]
fn issue_3788_stale_replaced_or_renamed_source_is_refused() {
    shipped_contracts();
    let mut replaced = PivotApp::boot();
    assert!(replaced.open(), "pivot dialog opened");
    replaced.set_workbook("book-other", 0);
    replaced.submit();
    assert_eq!(replaced.requests.len(), 0, "stale dialog issues no pivot request");
    assert!(
        replaced.result_text.contains("another worksheet"),
        "explains the source changed: {}",
        replaced.result_text
    );

    let mut renamed = PivotApp::boot();
    assert!(renamed.open(), "pivot dialog opened");
    renamed.rename_worksheet("book-budget", 1, "Actual revised");
    renamed.submit();
    assert_eq!(renamed.requests.len(), 0, "renamed source issues no pivot request");
    assert!(
        renamed.result_text.contains("another worksheet"),
        "renamed source is reported as stale: {}",
        renamed.result_text
    );
    renamed.rename_worksheet("book-budget", 1, "Actual");
}

#[test]
fn issue_3788_core_index_fallback_and_missing_signal_refusal() {
    shipped_contracts();
    let mut core = PivotApp::boot();
    core.set_instance_absent(Some(1));
    assert!(core.open(), "pivot dialog opened");
    assert!(
        core.source_label.contains("Actual"),
        "source label names Actual: {}",
        core.source_label
    );
    core.submit();
    assert_eq!(core.requests.len(), 1, "one pivot request was issued");
    assert_eq!(
        core.requests[0].body.worksheet_index, 1,
        "core index 1 is bound, not worksheet 0"
    );
    assert_eq!(
        core.requests[0].body.worksheet_name, "Actual",
        "request names Actual"
    );
    core.resolve_next();
    assert!(core.result_text.contains("600"), "renders Actual's 600");

    let mut missing = PivotApp::boot();
    missing.set_instance_absent(None);
    assert!(!missing.open(), "no dialog is opened without a source");
    assert_eq!(missing.requests.len(), 0, "no pivot request was issued");
    assert!(
        missing.notices.iter().any(|text| text.contains("spreadsheet")),
        "the refusal explains that a spreadsheet is not loaded: {:?}",
        missing.notices
    );
    assert!(!missing.modal_open, "refusal leaves no pivot dialog open");
}
