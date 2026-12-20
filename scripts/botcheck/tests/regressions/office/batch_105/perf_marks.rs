use super::support::{
    absent, between, count_matches, find_index, read, require_file, require_text,
};

const MARKS: &str = "botui/ui/suite/js/office-perf-marks.js";
const DOCS_SAVE: &str = "botui/ui/suite/docs/modules/02_save.js";
const SHEET_SAVE: &str = "botui/ui/suite/sheet/sheet-inline/01_sidebar_b.js";
const SHEET_EXPORT: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/12_export.js";
const SLIDES_EVENTS: &str = "botui/ui/suite/slides/modules/04_events.js";
const GRID_GEOMETRY: &str = "botui/ui/suite/sheet/js/constants/02_grid_geometry.js";
const GRID_EDITING: &str = "botui/ui/suite/sheet/js/constants/04_grid_editing.js";
const GRID_BOOT: &str = "botui/ui/suite/sheet/js/constants/06_boot.js";
const SHEET_SORT: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/11_sort.js";

const PII_FIELDS: &[&str] = &[
    "docId",
    "resourceId",
    "token",
    "email",
    "userId",
    "tenantId",
    "fileName",
    "content:",
];

struct Hook {
    path: &'static str,
    label: &'static str,
    line: &'static str,
    fn_marker: &'static str,
    end_marker: &'static str,
    success: Option<&'static str>,
    failure: Option<&'static str>,
}

#[test]
fn perf_signal_dispatch_and_report_expose_only_normalized_pii_free_fields() {
    let src = read(MARKS);

    require_file(MARKS, r#"var NO_LABEL = "unknown";"#, "unknown fallback label exists");
    require_file(MARKS, "var KNOWN_APPS = (", "app allowlist is declared");
    require_file(MARKS, "var KNOWN_FORMATS = (", "format allowlist is declared");
    require_file(
        MARKS,
        "if (KNOWN_APPS.indexOf(lower) !== -1) return lower.slice(0, maxLength || 32);",
        "label() only returns allowlisted app ids",
    );
    require_file(
        MARKS,
        "return KNOWN_FORMATS.indexOf(lower) !== -1 ? lower : NO_LABEL;",
        "formatLabel() only returns allowlisted formats",
    );

    let dispatch = between(
        MARKS,
        "global.gbPerfSignal = function (appId, stage, format) {",
        "global.GBOfficePerf = api;",
    );
    let names = between(MARKS, "var names = {", "var name = names[stage];");
    for pair in [
        r#"save: "gb:office-saved", exported: "gb:office-exported","#,
        r#"export: "gb:office-exported", slide: "gb:office-slide", recalc: "gb:office-recalc""#,
    ] {
        require_text(&names, pair, "stage-to-event map entry");
    }
    assert_eq!(
        count_matches(&names, ": \""),
        5,
        "the stage map must have exactly five entries"
    );

    for line in [
        "var detail = { appId: label(appId, 32), stage: stage };",
        r#"if (stage === "export" || stage === "exported") detail.format = formatLabel(format);"#,
        "global.document.dispatchEvent(new global.CustomEvent(name, { detail: detail }));",
    ] {
        require_text(&dispatch, line, "dispatcher line");
    }
    assert_eq!(
        count_matches(&dispatch, "var detail ="),
        1,
        "dispatcher must build exactly one detail object"
    );
    let detail = between(
        MARKS,
        "var detail = { appId: label(appId, 32), stage: stage };",
        "} catch (e) {",
    );
    for field in PII_FIELDS {
        let field = *field;
        absent(&detail, &[field], &format!("CustomEvent detail must not carry {field}"));
    }

    let label_pos = find_index(&src, "function label(value, maxLength) {", "label fn");
    let dispatch_pos = find_index(
        &src,
        "global.gbPerfSignal = function (appId, stage, format) {",
        "dispatch fn",
    );
    let api_pos = find_index(&src, "global.GBOfficePerf = api;", "api object");
    assert!(
        label_pos < dispatch_pos && dispatch_pos < api_pos,
        "label() -> gbPerfSignal -> GBOfficePerf must appear in that order"
    );
    let map_pos = find_index(&dispatch, "var names = {", "names table");
    let detail_pos = find_index(&dispatch, "var detail =", "detail object");
    let send_pos = find_index(&dispatch, "global.document.dispatchEvent(", "dispatch event");
    assert!(
        map_pos < detail_pos && detail_pos < send_pos,
        "names table -> detail -> dispatchEvent must appear in that order"
    );

    let report = between(MARKS, "function report() {", "var api = {");
    require_text(
        &report,
        "var result = { noPii: true, apps: {} };",
        "report must declare noPii: true",
    );
    for field in [
        "openToSave: duration(open, save),",
        "openToExport: duration(open, exported),",
        "openToSlide: duration(open, marks.slide || null),",
        "openToRecalc: duration(open, marks.recalc || null)",
    ] {
        require_text(&report, field, &format!("report must expose {field}"));
    }
    assert_eq!(
        count_matches(&report, "duration("),
        7,
        "report must expose exactly seven duration fields"
    );
    for field in PII_FIELDS {
        let field = *field;
        absent(&report, &[field], &format!("report must not carry {field}"));
    }
}

#[test]
fn every_shipped_office_ui_hook_dispatches_correct_app_and_stage() {
    let hooks = [
        Hook {
            path: DOCS_SAVE,
            label: "docs save",
            line: r#"if (typeof window.gbPerfSignal === "function") window.gbPerfSignal("docs", "save");"#,
            fn_marker: "function scheduleSave(id, content) {",
            end_marker: "function docsCloseName(article) {",
            success: Some(r#"docsT("docs-all-changes-saved", "All changes saved")"#),
            failure: Some(".catch(function (err) {"),
        },
        Hook {
            path: SHEET_SAVE,
            label: "sheet save",
            line: r#"if (typeof window.gbPerfSignal === "function") window.gbPerfSignal("sheet", "save");"#,
            fn_marker: "function saveSheet(arg) {",
            end_marker: "document.addEventListener('keydown', function(e) {",
            success: Some("return j;"),
            failure: Some(".catch(function(err) {"),
        },
        Hook {
            path: SHEET_EXPORT,
            label: "sheet export",
            line: r#"if (typeof window.gbPerfSignal === "function") window.gbPerfSignal("sheet", "export", job.format);"#,
            fn_marker: "function exportFormat(format, ext) {",
            end_marker: "function showToast(msg, ok, retry) {",
            success: Some("download(blob, job.filename);"),
            failure: Some(".catch(function (err) {"),
        },
        Hook {
            path: SLIDES_EVENTS,
            label: "slides transition",
            line: r#"if (typeof window.gbPerfSignal === "function") window.gbPerfSignal("slides", "slide");"#,
            fn_marker: "function gbSlidesMarkTransition() {",
            end_marker: "window.refreshSlideView = function (slideIndex, options) {",
            success: None,
            failure: None,
        },
        Hook {
            path: GRID_GEOMETRY,
            label: "sheet recalc",
            line: r#"if (typeof window.gbPerfSignal === "function") window.gbPerfSignal("sheet", "recalc");"#,
            fn_marker: "function markSheetRecalc() {",
            end_marker: "D.markSheetRecalc = markSheetRecalc;",
            success: None,
            failure: None,
        },
    ];

    for hook in &hooks {
        let src = read(hook.path);
        assert_eq!(
            count_matches(&src, "window.gbPerfSignal(\""),
            1,
            "{} must have exactly one dispatcher call",
            hook.label
        );
        require_file(hook.path, hook.line, &format!("{} must dispatch its exact app/stage", hook.label));
        let span = between(hook.path, hook.fn_marker, hook.end_marker);
        require_text(&span, hook.line, &format!("{} hook must live inside its handler", hook.label));
    }

    for hook in hooks.iter().take(3) {
        let span = between(hook.path, hook.fn_marker, hook.end_marker);
        if let (Some(success_marker), Some(failure_marker)) = (hook.success, hook.failure) {
            let success = find_index(&span, success_marker, &format!("{} success", hook.label));
            let dispatch = find_index(&span, hook.line, &format!("{} dispatch", hook.label));
            let failure = find_index(&span, failure_marker, &format!("{} failure", hook.label));
            assert!(
                success < dispatch && dispatch < failure,
                "{} must dispatch only after a successful response :: <{}>",
                hook.label,
                span.chars().take(260).collect::<String>()
            );
        }
    }

    require_file(
        GRID_GEOMETRY,
        "D.markSheetRecalc = markSheetRecalc;",
        "the recalc mark helper is exported for the grid edit paths",
    );
    let refresh = between(
        SLIDES_EVENTS,
        "window.refreshSlideView = function (slideIndex, options) {",
        "function injectCanvasStyles() {",
    );
    let mark_call = find_index(&refresh, "gbSlidesMarkTransition();", "slide mark call");
    let ajax = find_index(&refresh, "htmx.ajax(", "slide view ajax");
    assert!(
        mark_call < ajax,
        "the slide mark must run when a slide view (including thumbnails) refreshes"
    );
}

#[test]
fn sheet_recalc_mark_fires_only_after_cells_are_applied_and_rendered() {
    let rr = between(
        GRID_GEOMETRY,
        "VirtualGrid.requestRange = function (afterApply, options) {",
        "VirtualGrid.renderRowHeaders = function (range) {",
    );
    for line in [
        "if (seq !== self.requestSeq || (issuedScope !== undefined && self.currentCacheScope() !== issuedScope)) return;",
        "self.cells.applyServerBatch(data.cells, keepLocal);",
        "self.cells.set(k, data.cells[k]);",
        "self.render();",
        r#"if (typeof afterApply === "function") afterApply();"#,
        ".catch(function (err) {",
    ] {
        require_text(&rr, line, "requestRange must contain required line");
    }
    let stale = find_index(
        &rr,
        "if (seq !== self.requestSeq || (issuedScope !== undefined && self.currentCacheScope() !== issuedScope)) return;",
        "stale guard",
    );
    let apply = find_index(&rr, "self.cells.applyServerBatch(data.cells, keepLocal);", "apply cells");
    let render = find_index(&rr, "self.render();", "render");
    let callback = find_index(
        &rr,
        r#"if (typeof afterApply === "function") afterApply();"#,
        "afterApply callback",
    );
    let failure = find_index(&rr, ".catch(function (err) {", "requestRange catch");
    assert!(
        stale < apply && apply < render && render < callback && callback < failure,
        "stale guard -> cells applied -> render -> afterApply -> catch order required"
    );
    assert_eq!(
        count_matches(&rr, "afterApply();"),
        1,
        "requestRange must invoke the callback exactly once"
    );
    let after_failure = match rr.get(failure..) {
        Some(part) => part,
        None => "",
    };
    absent(
        after_failure,
        &["afterApply"],
        "the recalc callback must never run on a failed fetch",
    );

    let passive = |path: &str, start: &str, end: &str, call: &str, label: &str| {
        let span = between(path, start, end);
        require_text(&span, call, &format!("{label} must still refresh a range"));
        absent(&span, &["markSheetRecalc"], &format!("{label} must not signal recalc"));
        absent(&span, &["afterApply"], &format!("{label} must not pass a callback"));
    };
    passive(
        GRID_GEOMETRY,
        "VirtualGrid.onScroll = function () {",
        "VirtualGrid.getOrCreateHeaderColNode = function (idx) {",
        "this.requestRange();",
        "scroll",
    );
    passive(
        GRID_BOOT,
        r#"window.addEventListener("resize", function () {"#,
        "function initCollab(scopeBody) {",
        "g.requestRange();",
        "resize",
    );
    passive(
        GRID_BOOT,
        "function formatSelectedRange(payload, gridOrCtx) {",
        "function cellRefPosition(ref) {",
        "grid.requestRange();",
        "format",
    );
    passive(
        SHEET_SORT,
        "function reloadFromServer() {",
        "function openMenu(col, anchor) {",
        "g.requestRange();",
        "sort",
    );

    let edit = between(
        GRID_EDITING,
        "VirtualGrid.onCellBlur = function (e) {",
        "VirtualGrid.onCellKeyDown = function (e) {",
    );
    let ok_edit = find_index(&edit, "if (res && res.success) {", "cell write success");
    let edit_hook = find_index(
        &edit,
        "self.requestRange(D.markSheetRecalc);",
        "cell write recalc hook",
    );
    assert!(
        ok_edit < edit_hook,
        "only a successful cell write requests the recalc callback"
    );
    let formula = between(
        GRID_BOOT,
        "  function commitCellEdit(ref, value, options) {",
        "  D.commitCell = commitCellEdit;",
    );
    let ok_formula = find_index(&formula, r#"outcome.status === "committed""#, "committed status");
    let formula_hook = find_index(
        &formula,
        "if (grid.requestRange) grid.requestRange(D.markSheetRecalc);",
        "formula-bar recalc hook",
    );
    assert!(
        ok_formula < formula_hook,
        "only an acknowledged formula-bar edit requests the recalc callback"
    );
}
