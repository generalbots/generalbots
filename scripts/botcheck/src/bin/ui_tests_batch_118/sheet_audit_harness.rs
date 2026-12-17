use super::support::{exists, read, require_match, require_text};

const HARNESS: &str = "botui/ui/suite/tests/webtest-sheet-audit/00_harness.js";
const MODULE_DIR: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/";

pub const ORDER: &[&str] = &[
    "25_audit_graph.js",
    "25a_audit_reports.js",
    "26_audit_eval.js",
    "26a_audit_engine.js",
    "27_audit_panel.js",
    "28_audit_sections.js",
    "28a_audit_sections2.js",
    "29_audit_overlay.js",
    "30_audit_boot.js",
];

#[test]
fn audit_harness_declares_order_constants_and_engine_factory() {
    let harness = read(HARNESS);
    require_text(
        &harness,
        "var MODULE_DIR = \"sheet/js/modules-sheet-advanced/\";",
        "module dir constant",
    );
    require_text(&harness, "var FIXED_NOW = Date.UTC(2026, 0, 15, 12, 0, 0);", "fixed clock");
    require_text(&harness, "var FIXED_SHEET_ID = \"sheet-audit-2491\";", "fixed sheet id");
    for file in ORDER {
        require_text(&harness, &format!("\"{file}\""), &format!("ORDER contains {file}"));
        assert!(exists(&format!("{MODULE_DIR}{file}")), "missing audit module {file}");
    }
    assert_eq!(ORDER.len(), 9, "expected nine shipped modules");
    require_match(&harness, r"function createEngine\(\)", "engine factory exists");
    require_text(&harness, "name: \"audit-book\"", "fixture workbook name");
    require_text(&harness, "{ name: \"Sheet1\", data: {} }", "first fixture sheet");
    require_text(&harness, "{ name: \"Sheet2\", data: {} }", "second fixture sheet");
    require_text(&harness, "function setCell(book, sheetIdx, row, col, data)", "setCell helper");
    require_text(&harness, "var context = vm.createContext(sandbox);", "vm sandbox created");
    require_match(
        &harness,
        r"ORDER\.forEach\(function \(fileName\) \{\s*vm\.runInContext\(source\(fileName\), context, \{ filename: fileName \}\);\s*\}\);",
        "all nine modules execute in one shared sandbox",
    );
}

#[test]
fn audit_harness_stubs_browser_apis_and_deterministic_clock() {
    let harness = read(HARNESS);
    require_text(&harness, "readyState: \"complete\"", "document marked ready");
    require_text(&harness, "getAttribute: function () { return \"en\"; }", "fixed locale");
    require_text(&harness, "localStorage: dom.makeStorage()", "localStorage stub");
    require_text(&harness, "CustomEvent: function (type, options)", "CustomEvent stub");
    require_text(&harness, "SheetDefaults: {", "SheetDefaults stub");
    require_text(&harness, "getActiveSheetInstance: function () { return inst; }", "active sheet instance");
    require_text(&harness, "SheetVirtualGrid: grid", "virtual grid stub");
    require_text(&harness, "currentSheetId: function () { return FIXED_SHEET_ID; }", "sheet id stub");
    require_text(&harness, "wsIndex: function () { return index; }", "sheet index stub");
    require_text(&harness, "colX: function (c) { return 48 + c * 96; }", "column geometry stub");
    require_text(&harness, "setRange: function ()", "range selection recorder");
    require_text(&harness, "switchWorksheet: function (next)", "switch recorder");
    require_text(&harness, "getLocale: function () { return \"en\"; }", "SheetI18n locale");
    require_text(&harness, "gbFormatTime: function () { return \"12:00:00\"; }", "time formatter stub");
    require_text(&harness, "function MutationObserver(callback)", "MutationObserver stub");
    require_text(&harness, "requestAnimationFrame: function (cb)", "rAF queue stub");
    require_text(&harness, "setTimeout: function (cb)", "setTimeout queue stub");
    require_text(&harness, "Date: dom.makeFixedDate(FIXED_NOW)", "fixed Date stub");
    require_text(&harness, "navigator: { clipboard: { writeText:", "clipboard stub");
    require_text(&harness, "var out = fallback == null ? String(key) : String(fallback);", "gbT fallback semantics");
    require_text(&harness, "out = out.split(\"{\" + name + \"}\").join(String(params[name]));", "gbT interpolation");
    require_text(&harness, "function flushRaf()", "rAF flush helper");
    require_text(&harness, "function triggerMutation()", "mutation trigger helper");
    require_text(&harness, "function setSelection(value)", "selection setter");
    require_text(&harness, "function setBook(next)", "book setter");
    require_text(&harness, "function dispatchDoc(type)", "document event dispatch helper");
}

#[test]
fn audit_harness_exposes_assertion_and_result_api() {
    let harness = read(HARNESS);
    for export in [
        "test: test",
        "staticTest: staticTest",
        "knownBug: knownBug",
        "assert: assert",
        "equal: equal",
        "deep: deep",
        "throws: throws",
        "sourceHas: sourceHas",
        "sourceLacks: sourceLacks",
        "rootHas: rootHas",
        "finish: finish",
        "createEngine: createEngine",
        "makeBook: makeBook",
        "setCell: setCell",
        "readSuite: readSuite",
        "readRoot: readRoot",
        "source: source",
    ] {
        require_text(&harness, export, &format!("harness exports {export}"));
    }
    require_text(
        &harness,
        "\"SHEET FORMULA AUDITING \\u2014 OFFLINE TEST RESULTS (#2491)\"",
        "report title",
    );
    require_text(&harness, "function test(name, fn) { run(name, \"RUNTIME\", fn); }", "runtime test recorder");
    require_text(
        &harness,
        "function knownBug(name, fn) { run(\"KNOWN BUG \\u2014 \" + name, \"KNOWN BUG\", fn); }",
        "known bug recorder",
    );
    require_text(&harness, "process.exitCode = FAIL > 0 ? 1 : 0;", "exit code set from failures");
    require_text(&harness, "MODE: one vm sandbox; nine real shipped IIFEs", "mode report line");
}
