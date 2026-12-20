//! Offline Rust contracts for epic #4204 (Sheets charts/pivots range
//! selection through Excel reopen) and its children #4211-#4216.
//!
//! Reads shipped JS sources without spawning node, python, a server or a
//! browser. Catalogue parity lives in issue_4204_sheet_catalogs.rs and backend
//! persistence invariants in issue_4204_sheet_backend.rs.

use std::env;
use std::fs;
use std::path::PathBuf;

fn repo_file(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(relative))
        .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn suite_file(name: &str) -> String {
    repo_file(&format!(
        "botui/ui/suite/sheet/js/modules-sheet-advanced/{name}"
    ))
}

fn assert_contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

fn assert_absent(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "{label}: must not contain `{needle}`");
}

fn between<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    let start_at = source
        .find(start)
        .unwrap_or_else(|| panic!("missing start `{start}`"));
    let rest = &source[start_at + start.len()..];
    let end_at = rest
        .find(end)
        .unwrap_or_else(|| panic!("missing end `{end}` after `{start}`"));
    &rest[..end_at]
}

#[test]
fn chart_picker_localizes_parameters_and_places_new_charts_off_selection() {
    let picker = suite_file("37_charting_picker.js");
    assert_contains(
        &picker,
        "function label(key, fallback, params) {\n    let text = t(key, fallback, params);",
        "picker label forwards placeholder parameters",
    );
    assert_contains(&picker, "text.split(\"{\" + name + \"}\").join(String(params[name]))", "fallback labels interpolate placeholders too");
    assert_contains(&picker, "function defaultPosition(rangeText)", "picker derives placement");
    assert_contains(&picker, "col = parsed.end.col + 2;", "chart sits right of selected range");
    assert_contains(&picker, "row = parsed.end.row + 2;", "chart wraps below wide ranges");
    assert_contains(
        &picker,
        "position: source.position || defaultPosition(rangeInput.value),",
        "new charts do not overlap the selected range",
    );
    assert_contains(
        &picker,
        "label(\"sheet-charting-status-preview\", \"Preview updated for {type}.\", {",
        "preview status passes type parameter",
    );
    assert_contains(
        &picker,
        "label(\"sheet-charting-status-applied\", \"Local chart added: {type}.\", {",
        "toast passes type parameter",
    );
    assert_contains(
        &picker,
        "type: label(\"sheet-charting-type-\" + selectedType, selectedType),",
        "picker type names are localized",
    );

    let editor = suite_file("18a_chart_editor.js");
    assert_contains(
        &editor,
        "t(\"sheet-charting-edit-title\", \"Edit chart\")",
        "editor dialog label is localized",
    );
    assert_contains(
        &editor,
        "const typeKey = \"sheet-charting-type-\" + pair[0];",
        "editor resolves type catalog keys",
    );
    assert_contains(
        &editor,
        "option.textContent = t(typeKey, pair[1]);",
        "editor type options use translations",
    );
    assert_contains(
        &editor,
        "field(t(\"sheet-charting-editor-data-range\", \"Data range\"), rangeInput)",
        "editor field labels are localized",
    );

    let charts = suite_file("18_charts.js");
    assert_contains(
        &charts,
        "chartText(\"sheet-charting-error-update\", \"Could not update the chart: {error}\", { error: e.message })",
        "chart update failures are localized with details",
    );
    assert_contains(
        &charts,
        "chartText(\"sheet-charting-default-title\", \"Chart\")",
        "rendered charts use a localized default title",
    );
    assert_contains(
        &charts,
        "chartText(\"sheet-charting-edit-hint-basic\", \"Double-click to edit\")",
        "chart edit affordance is localized",
    );
}

#[test]
fn chart_form_retry_is_not_blocked_by_pre_submit_busy_state() {
    let charts = suite_file("03_charts.js");
    assert_contains(
        &charts,
        "tr(\"sheet-charting-error-create\", \"Could not create the chart: {error}\"",
        "chart creation failures are localized",
    );
    assert_contains(
        &charts,
        "tr(\"sheet-charting-series-number\", \"Series {n}\", { n: index + 1 })",
        "preview series fallback is localized",
    );
    let submit = between(&charts, "function submitChartForm(form) {", "function reloadChartSheet(form) {");
    assert_absent(submit, "setFormBusy", "retry path must not pre-set busy state");
    assert_contains(submit, "form.requestSubmit()", "retry issues a native form submit");
    assert_contains(
        &charts,
        "setFormBusy(elt, true);",
        "htmx beforeRequest owns the busy flag",
    );
    assert_contains(
        &charts,
        "setFormBusy(form, false);",
        "afterRequest clears the busy flag for retry",
    );
    assert_contains(
        &charts,
        "if (form.dataset.chartSubmitting === \"true\") {",
        "duplicate submit guard remains in place",
    );
}

#[test]
fn pivot_engine_and_preview_handle_row_only_and_col_only_layouts() {
    let engine = suite_file("22b_pivot_engine.js");
    assert_contains(
        &engine,
        "if (rowFields.length && !rowSet[rk]) { rowSet[rk] = true; rowKeys.push(rk); }",
        "row-only guard prevents phantom row key for column-only pivots",
    );
    assert_contains(
        &engine,
        "if (colFields.length && !colSet[ck]) { colSet[ck] = true; colKeys.push(ck); }",
        "column guard prevents phantom blank column for row-only pivots",
    );
    assert_contains(
        &engine,
        "var rowAllSet = nullMap(), colAllSet = nullMap(), rowAllKeys = [], colAllKeys = [];",
        "engine keeps all observed keys for totals",
    );
    assert_contains(&engine, "rowAllKeys.forEach(function (rk) {", "row totals cover all observed rows");
    assert_contains(&engine, "colAllKeys.forEach(function (ck) {", "column totals cover all observed columns");
    assert_contains(
        &engine,
        "hasRowAxis: rowFields.length > 0, hasColAxis: colFields.length > 0,",
        "engine exposes axis presence",
    );
    assert_contains(
        &engine,
        "rowFieldNames: rowFields.map(function (field) { return field.name; }).filter(Boolean),",
        "engine exposes row field names for headers",
    );

    let preview = suite_file("22c2_pivot_preview.js");
    assert_contains(
        &preview,
        "var hasRowAxis = result.hasRowAxis !== undefined ? !!result.hasRowAxis : true;",
        "preview reads row-axis presence",
    );
    assert_contains(
        &preview,
        "var hasColAxis = result.hasColAxis !== undefined ? !!result.hasColAxis : colKeys.length > 0;",
        "preview reads column-axis presence",
    );
    assert_contains(
        &preview,
        "if (!hasColAxis) {\n      measures.forEach(function (measure) {",
        "row-only header renders measures without duplicate Total columns",
    );
    assert_contains(
        &preview,
        "var val = measureValueAt(result, entry, \"\", m);",
        "row-only body reads the empty column key",
    );
    assert_contains(
        &preview,
        "if (!visibleEntries.length && hasRowAxis) {",
        "column-only preview does not show a phantom empty row",
    );
    assert_contains(
        &preview,
        "var showTotalRow = hasColAxis",
        "column-only preview derives totals from column totals",
    );
    assert_contains(&preview, "result.subtotalCells", "preview keeps per-column subtotals");
    assert_absent(
        &preview,
        "entry.subtotal ? null : measureValueAt",
        "subtotal cells are never forced blank",
    );
    assert_contains(
        &preview,
        "var colValues = result.colTotalValues[colKey] || [];",
        "column totals stay guarded",
    );
    assert_contains(
        &preview,
        "state.pageRow = Math.max(0, Math.min(state.pageRow || 0, rowPages - 1))",
        "row page bounds stay clamped",
    );
    assert_contains(
        &preview,
        "state.pageCol = Math.max(0, Math.min(state.pageCol || 0, colPages - 1))",
        "column page bounds stay clamped",
    );

    let dialog = suite_file("22c_pivot_dialog.js");
    assert_contains(
        &dialog,
        "label(\"pivot-need-value\", \"Choose at least one value field.\")",
        "missing values preview error is localized",
    );
    assert_contains(&dialog, "state.previewToken = null; state.previewSeq += 1;", "new preview cancels old work");
    assert_contains(&dialog, "pct = Math.max(0, Math.min(100, pct));", "progress percentage stays clamped");

    let estimate = suite_file("22a2_pivot_estimate.js");
    assert_contains(&estimate, "t(\"pivot-estimate-max-rows\"", "row-limit estimate warning is localized");
    assert_contains(&estimate, "{ max: F.MAX_SOURCE_ROWS }", "row-limit warning passes max rows");
    assert_contains(&estimate, "t(\"pivot-estimate-blocked-cells\"", "blocked estimate message is localized");
    assert_contains(&estimate, "t(\"pivot-estimate-warn-cells\"", "large estimate warning is localized");
    assert_contains(&estimate, "{ cells: possible.toLocaleString() }", "cell warnings pass cell count");
}
