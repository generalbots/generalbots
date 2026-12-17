//! Port of `botui/ui/suite/tests/webtest-docs-table/00_harness.js`.

use super::support::{require_file, require_match, require_text, suite};

#[test]
fn table_harness_exports_runner_dom_and_fixture_helpers() {
    let harness = suite("tests/webtest-docs-table/00_harness.js");
    require_text(&harness, "\"use strict\";", "strict harness");
    for needle in [
        "var fs = require(\"fs\");",
        "var path = require(\"path\");",
        "var vm = require(\"vm\");",
        "var SUITE_DIR = path.resolve(__dirname, \"..\", \"..\");",
        "var TESTS_DIR = path.resolve(__dirname, \"..\");",
        "function test(name, fn) {",
        "function assert(condition, msg) {",
        "function readFile(relPath) {",
        "function fileExists(relPath) {",
        "function loadScript(relPath, sandbox) {",
        "function attributes(tagText) {",
        "function element(tagName, initialAttrs) {",
        "function parseTableHtml(html) {",
        "function makeRange(intersects) {",
        "function makeSelection(ranges) {",
        "function tableEnvironment(opts) {",
        "function report() {",
        "function finish() {",
        "process.exitCode = FAIL > 0 ? 1 : 0;",
        "module.exports = {",
        "DOCS RICH TABLE OFFLINE RESULTS (#2482)",
    ] {
        require_text(&harness, needle, "table harness helper");
    }
    for export in [
        "fs,", "path,", "SUITE_DIR,", "TESTS_DIR,", "test,", "assert,", "readFile,",
        "fileExists,", "loadScript,", "element,", "parseTableHtml,", "makeRange,",
        "makeSelection,", "tableEnvironment,", "log,", "finish,",
    ] {
        require_text(&harness, export, "table harness export");
    }
    require_text(
        &harness,
        "return fs.readFileSync(path.join(SUITE_DIR, relPath), \"utf8\");",
        "readFile resolves suite dir",
    );
    require_text(
        &harness,
        "var context = vm.isContext(sandbox) ? sandbox : vm.createContext(sandbox);",
        "loadScript reuses or creates context",
    );
    require_text(
        &harness,
        "var re = /([^\\s=/>]+)=\"([^\"]*)\"/g;",
        "attributes parser regex",
    );
    require_text(
        &harness,
        "var tableMatch = /^<table([^>]*)>([\\s\\S]*)<\\/table>$/.exec(String(html));",
        "parseTableHtml table regex",
    );
    require_text(
        &harness,
        "get rangeCount() { return list.length; },",
        "selection rangeCount",
    );
    require_text(&harness, "setRanges: function (next) {", "selection setRanges");
    require_text(
        &harness,
        "loadScript(\"docs/modules/33_tables_model.js\", sandbox);",
        "environment loads table model",
    );
    require_text(
        &harness,
        "loadScript(\"docs/modules/33b_tables_commit.js\", sandbox);",
        "environment loads table commit",
    );
    require_match(
        &harness,
        r#"attach: function \(table\) \{\s*article\.appendChild\(table\);"#,
        "attach installs table in article",
    );
}

#[test]
fn table_harness_contract_covers_table_modules_and_css() {
    for rel in [
        "tests/webtest-docs-table.js",
        "tests/webtest-docs-table/00_harness.js",
        "tests/webtest-docs-table/10_table.js",
        "docs/modules/33_tables_model.js",
        "docs/modules/33b_tables_commit.js",
        "docs/modules/35_tables_ui.js",
        "docs/modules/35c_tables_toolbar_placement.js",
        "docs/modules/35b_tables_dialogs.js",
        "docs/modules/34b_tables_format.js",
        "docs/modules/37_tables_nav.js",
        "docs/docs-tables.css",
        "docs/docs.html",
    ] {
        require_file(rel);
    }
}
