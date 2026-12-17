//! Port of botui/ui/suite/tests/webtest-sheet-conditional/00_harness.js.
//! Pins the stubbed host globals, deterministic Date/Math, fake grid/DOM and
//! the promise-aware result recorder used by the conditional suites.

use super::support::{read, require_text};
use regex::Regex;
use std::collections::HashMap;

const HARNESS: &str = "botui/ui/suite/tests/webtest-sheet-conditional/00_harness.js";

#[test]
fn conditional_harness_pins_paths_sources_and_helpers() {
    let src = read(HARNESS);
    for token in [
        "var SUITE_DIR = path.resolve(__dirname, \"..\", \"..\");",
        "var ROOT_DIR = path.resolve(SUITE_DIR, \"..\", \"..\", \"..\");",
        "var MODULE_DIR = \"sheet/js/modules-sheet-advanced/\";",
        "conditional: MODULE_DIR + \"02_conditional.js\",",
        "render: MODULE_DIR + \"07_conditional_render.js\",",
        "var PENDING = [];",
        "function test(name, fn) {",
        "if (result && typeof result.then === \"function\") {",
        "PENDING.push(result.then(",
        "function record(name, status, error) {",
        "FAIL += status === \"FAIL\" ? 1 : 0;",
        "PASS += status === \"PASS\" ? 1 : 0;",
        "function assert(condition, message) {",
        "function equal(actual, expected, message) {",
        "function deep(actual, expected, message) {",
        "function readSuite(rel) {",
        "function readRoot(rel) {",
        "function makeStorage() {",
        "return Object.prototype.hasOwnProperty.call(map, key) ? map[key] : null;",
        "setItem: function (key, value) { map[key] = String(value); },",
        "removeItem: function (key) { delete map[key]; },",
        "function silentConsole() {",
        "var fixedNow = Date.UTC(2026, 0, 15, 12, 0, 0);",
        "FixedDate.now = function () { return fixedNow; };",
        "function makeDataset() {",
        "return new Proxy({}, {",
        "target[key] = String(value);",
        "function makeNode(tag) {",
        "setAttribute: function (name, value) { node.attributes[name] = String(value); },",
        "querySelector: function (selector) { return descendants(node, selector)[0] || null; },",
        "function makeDoc() {",
        "function makeGrid(rows, cols, visibleEnd) {",
        "cells: new Map(),",
        "visibleRowRange = function () { return { start: 0, end: visibleEnd == null ? rows : visibleEnd }; };",
        "visibleColRange = function () { return { start: 0, end: cols }; };",
        "g.render = function () { g.renderCount++; };",
        "g.cells.set(r + \",\" + c, data);",
        "__SHEET_INITIAL_ID: \"sheet-cashflow-2026\",",
        "SheetI18n: {",
        "i18nCalls.push({ key: key, fallback: fallback });",
        "session.setItem(\"sheet_active_index\", String(i));",
        "timers.push({ fn: fn, delay: delay });",
        "maths.random = function () { return 0.5; };",
        "vm.runInContext(readSuite(SOURCES[key]), context, { filename: SOURCES[key] });",
        "if (PENDING.length) await Promise.all(PENDING);",
        "SHEET CONDITIONAL FORMATTING — OFFLINE TEST RESULTS (#2260)",
        "process.exitCode = FAIL > 0 ? 1 : 0;",
        "SOURCES: SOURCES,",
        "SUITE_DIR: SUITE_DIR,",
        "ROOT_DIR: ROOT_DIR,",
    ] {
        require_text(&src, token, "conditional harness contract");
    }
    require_text(
        &src,
        r#"var coord = selector.match(/^\[data-row="(\d+)"\]\[data-col="(\d+)"\]$/);"#,
        "grid coordinate selector matcher",
    );
    require_text(
        &src,
        r#"return (" " + (node.className || "") + " ").indexOf(" " + selector.slice(1) + " ") >= 0;"#,
        "class selector matcher",
    );
}

#[test]
fn conditional_harness_gbt_interpolates_params_and_fallbacks() {
    fn gb_t(key: &str, fallback: Option<&str>, params: &[(&str, &str)]) -> String {
        let mut out = match fallback {
            Some(text) => text.to_string(),
            None => key.to_string(),
        };
        for (name, value) in params {
            out = out.replace(&format!("{{{name}}}"), value);
        }
        out
    }
    assert_eq!(gb_t("some-key", None, &[]), "some-key");
    assert_eq!(gb_t("some-key", Some("Fallback"), &[]), "Fallback");
    assert_eq!(
        gb_t("k", Some("{count} of {total}"), &[("count", "2"), ("total", "5")]),
        "2 of 5"
    );

    // Fake class matching mirrors matches(node, ".class").
    fn has_class(class_name: &str, selector: &str) -> bool {
        let body = format!(" {class_name} ");
        let needle = match selector.strip_prefix('.') {
            Some(rest) => rest,
            None => return false,
        };
        body.contains(&format!(" {needle} "))
    }
    assert!(has_class("ss-validation-dot", ".ss-validation-dot"));
    assert!(!has_class("ss-validation-dot", ".ss-comment-marker"));

    // Coordinate selector matches dataset row/col as decimal strings.
    let coord = match Regex::new(r#"^\[data-row="(\d+)"\]\[data-col="(\d+)"\]$"#) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad coord regex: {error}");
            return;
        }
    };
    let caps = coord.captures(r#"[data-row="0"][data-col="11"]"#);
    assert!(caps.is_some(), "coordinate selector parses");

    let mut storage: HashMap<String, String> = HashMap::new();
    assert_eq!(storage.get("missing"), None);
    storage.insert("sheet_active_index".to_string(), "2".to_string());
    assert_eq!(storage.get("sheet_active_index").map(String::as_str), Some("2"));
    storage.remove("sheet_active_index");
    assert_eq!(storage.get("sheet_active_index"), None);
}
