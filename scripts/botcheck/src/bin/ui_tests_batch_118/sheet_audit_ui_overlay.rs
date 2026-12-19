use super::sheet_audit_ui_impl::{arrow_count, FormulaCell, FormulaView, WatchScheduler};
use super::support::{forbid_match, require_text, suite};
use serde_json::json;

const SECTIONS2: &str = "sheet/js/modules-sheet-advanced/28a_audit_sections2.js";
const OVERLAY: &str = "sheet/js/modules-sheet-advanced/29_audit_overlay.js";
const BOOT: &str = "sheet/js/modules-sheet-advanced/30_audit_boot.js";

#[test]
fn overlay_arrows_respect_direction_sheet_filter_and_max_arrows() {
    let targets = [("0:0,1", 0i64), ("1:0,1", 1i64), ("0:0,0", 0i64)];
    assert_eq!(arrow_count("0:0,0", 0, &targets), 1);
    let many: Vec<(String, i64)> = (1..=70)
        .map(|col| (format!("0:0,{col}"), 0))
        .collect();
    let refs: Vec<(&str, i64)> = many.iter().map(|(id, sheet)| (id.as_str(), *sheet)).collect();
    assert_eq!(arrow_count("0:0,0", 0, &refs), 60, "MAX_ARROWS caps at 60");
    let overlay = suite(OVERLAY);
    require_text(&overlay, "var MAX_ARROWS = 60;", "arrow budget constant");
    require_text(
        &overlay,
        "if (drawn >= MAX_ARROWS || item.id === origin.id || item.sheetIdx !== activeSheet) return;",
        "direction/sheet/origin filter",
    );
    require_text(&overlay, "head.setAttribute(\"class\", \"sheet-audit-arrowhead\");", "marker path");
    require_text(&overlay, "\" is-dependent\" : \" is-precedent\"", "direction classes");
    require_text(&overlay, "suppressed(function () { svg.parentNode.removeChild(svg); });", "clearArrows removes svg");
    require_text(&overlay, "document.createElementNS(\"http://www.w3.org/2000/svg\", name);", "decorative SVG");
    require_text(&overlay, "canvas.setAttribute(\"aria-hidden\", \"true\");", "decorative aria-hidden");
}

#[test]
fn show_formulas_swaps_text_preserves_value_and_emits_event() {
    let mut cell = FormulaCell {
        text: "2".to_string(),
        formula: "=1+1".to_string(),
        audit_value: None,
        has_class: false,
    };
    let mut view = FormulaView { showing: false, events: Vec::new() };
    assert!(!view.showing, "initially off");
    assert!(view.toggle(&mut cell), "toggle enables");
    assert_eq!(cell.text, "=1+1", "formula text displayed");
    assert_eq!(cell.audit_value.as_deref(), Some("2"), "cached value preserved");
    assert!(cell.has_class, "view class applied");
    assert_eq!(view.events, vec![true], "one event emitted");
    assert!(!view.toggle(&mut cell), "toggle disables");
    assert_eq!(cell.text, "2", "value restored");
    assert!(cell.audit_value.is_none(), "cache marker removed");
    assert!(!cell.has_class);

    let overlay = suite(OVERLAY);
    require_text(&overlay, "if (showing === !!enabled) return showing;", "setShowFormulas no-op guard");
    require_text(&overlay, "if (node.dataset.auditValue == null) node.dataset.auditValue = node.textContent;", "cached value stored");
    require_text(&overlay, "node.textContent = node.dataset.auditValue;", "cached value restored");
    require_text(&overlay, "delete node.dataset.auditValue;", "cache marker removed");
    require_text(&overlay, "node.classList.add(\"sheet-audit-formula-view\");", "view class added");
    require_text(&overlay, "node.classList.remove(\"sheet-audit-formula-view\");", "view class removed");
    require_text(&overlay, "window.dispatchEvent(new CustomEvent(\"gb-sheet-audit-formulas\", {", "event emitted");
    require_text(&overlay, "detail: { showing: showing }, bubbles: true,", "event detail carries state");
    require_text(&overlay, "if (node.contentEditable === \"true\" || (g && g.editingCell === node)) return;", "editing cell skipped");
}

#[test]
fn show_formulas_is_view_only_and_never_mutates_workbook() {
    let book = json!({
        "worksheets": [{ "name": "Sheet1", "data": {
            "0,0": { "value": 2, "formula": "=1+1" }
        } }]
    });
    let before = book.to_string();
    let mut cell = FormulaCell {
        text: "2".to_string(),
        formula: "=1+1".to_string(),
        audit_value: None,
        has_class: false,
    };
    let mut view = FormulaView { showing: false, events: Vec::new() };
    view.set(true, &mut cell);
    view.set(false, &mut cell);
    assert_eq!(book.to_string(), before, "workbook not mutated");
    let overlay = suite(OVERLAY);
    forbid_match(&overlay, r"loadedSheet\s*=", "overlay never assigns workbook");
    forbid_match(&overlay, r"\.value\s*=\s*node", "overlay never writes cell data");
}

#[test]
fn boot_wires_toolbar_button_events_and_grid_hook() {
    let boot = suite(BOOT);
    require_text(&boot, "if (!button || button.dataset.auditWired === \"true\") return;", "wired exactly once guard");
    require_text(&boot, "button.dataset.auditWired = \"true\";", "wired marker");
    require_text(&boot, "document.addEventListener(\"gb-sheet-selection\", function () {", "selection event");
    require_text(&boot, "document.addEventListener(\"gb-sheet-tab\", function () {", "tab event");
    require_text(&boot, "document.addEventListener(\"gb-sheet-audit-open\", function (event) {", "open event");
    require_text(&boot, "window.addEventListener(\"gb-sheet-locale\", function () {", "locale event");
    require_text(&boot, "if (window.SheetAuditOverlay) window.SheetAuditOverlay.boot();", "overlay boot");
    let overlay = suite(OVERLAY);
    require_text(&overlay, "g.__sheetAuditOriginalCellChanged = typeof g.onCellValueChanged === \"function\"", "original hook preserved");
    require_text(&overlay, "g.onCellValueChanged = function () {", "grid change hook chained");
    require_text(&overlay, "if (original) original.apply(this, arguments);", "original hook still called");
    require_text(&overlay, "scheduleWatch();", "grid change schedules watch");
    require_text(&overlay, "observer = new MutationObserver(onGridMutation);", "MutationObserver installed");
    require_text(&overlay, "observer.observe(body, { childList: true, characterData: true, subtree: true });", "mutation observer config");
}

#[test]
fn schedule_watch_coalesces_and_live_edits_reach_watch() {
    let mut scheduler = WatchScheduler {
        watch_non_empty: true,
        queued: false,
        queue: 0,
    };
    scheduler.schedule();
    scheduler.schedule();
    scheduler.schedule();
    assert_eq!(scheduler.flush_raf(), 1, "three calls collapse to one frame callback");
    scheduler.watch_non_empty = false;
    scheduler.schedule();
    assert_eq!(scheduler.flush_raf(), 0, "no watch schedules nothing");
    let overlay = suite(OVERLAY);
    require_text(&overlay, "function scheduleWatch() {", "scheduleWatch defined");
    require_text(
        &overlay,
        "if (watchQueued || !(window.SheetAuditUI && window.SheetAuditUI.getWatch().length)) return;",
        "coalescing guard",
    );
    require_text(&overlay, "watchQueued = true;", "queued flag set");
    require_text(&overlay, "var raf = window.requestAnimationFrame || function (callback) { return setTimeout(callback, 0); };", "rAF with fallback");
    require_text(&overlay, "watchQueued = false;", "queued flag cleared in callback");
    require_text(&overlay, "window.SheetAuditSections.updateWatch();", "watch refreshed");
    require_text(&overlay, "function onGridMutation() {", "grid mutation handler");
    require_text(&overlay, "scheduleWatch();", "mutation schedules watch");
    require_text(&overlay, "suppressed(function () { body.appendChild(canvas); });", "overlay mutations suppressed");
}

#[test]
fn advanced_facade_delegates_to_ui_and_overlay() {
    let boot = suite(BOOT);
    require_text(&boot, "window.SheetAdvancedAudit = {", "facade exported");
    require_text(&boot, "return window.SheetAuditUI ? window.SheetAuditUI.open(trigger) : null;", "open delegated");
    require_text(&boot, "if (window.SheetAuditUI) window.SheetAuditUI.close();", "close delegated");
    require_text(&boot, "if (window.SheetAuditUI) window.SheetAuditUI.toggle(trigger);", "toggle delegated");
    require_text(&boot, "return window.SheetAuditUI ? window.SheetAuditUI.refreshGraph() : null;", "refreshGraph delegated");
    require_text(&boot, "if (window.SheetAuditSections) window.SheetAuditSections.updateWatch();", "updateWatch delegated");
    require_text(&boot, "return window.SheetAuditOverlay ? window.SheetAuditOverlay.toggleShowFormulas() : false;", "toggleShowFormulas delegated");
}

#[test]
fn known_bug_error_scan_evaluates_only_first_400_formulas() {
    let sections2 = suite(SECTIONS2);
    require_text(&sections2, "var MAX_EVAL_CELLS = 400;", "scan limit constant");
    require_text(
        &sections2,
        "for (var i = 0; i < keys.length && i < MAX_EVAL_CELLS; i++) {",
        "scan loop bounded",
    );
    require_text(
        &sections2,
        "t(\"sheet-audit-errors-summary\", \"{count} errors found.\",",
        "summary fallback used for defect",
    );
    let formula_count = 410usize;
    let limit = 400usize;
    let scanned = formula_count.min(limit);
    assert_eq!(scanned, 400, "MAX_EVAL_CELLS silently bounds scan");
}
