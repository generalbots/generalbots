use super::support::{read, require_text, suite_exists};

#[test]
fn docs_find_harness_exposes_runner_and_vm_helpers() {
    let harness = read("botui/ui/suite/tests/webtest-docs-find/00_harness.js");
    require_text(&harness, "\"use strict\";", "strict harness");
    require_text(&harness, "var fs = require(\"fs\");", "fs module");
    require_text(&harness, "var path = require(\"path\");", "path module");
    require_text(&harness, "var vm = require(\"vm\");", "vm module");
    require_text(
        &harness,
        "var SUITE_DIR = path.resolve(__dirname, \"..\", \"..\");",
        "suite dir",
    );
    require_text(
        &harness,
        "var TESTS_DIR = path.resolve(__dirname, \"..\");",
        "tests dir",
    );
    require_text(&harness, "function test(name, fn) {", "test runner");
    require_text(&harness, "RESULTS.push({ name: name, status: \"PASS\" });", "pass record");
    require_text(
        &harness,
        "RESULTS.push({ name: name, status: \"FAIL\", error: e.message });",
        "fail record",
    );
    require_text(&harness, "function assert(condition, msg) {", "assert helper");
    require_text(
        &harness,
        "if (!condition) throw new Error(msg || \"Assertion failed\");",
        "assert throws",
    );
    require_text(&harness, "function readFile(relPath) {", "readFile helper");
    require_text(
        &harness,
        "return fs.readFileSync(path.join(SUITE_DIR, relPath), \"utf8\");",
        "readFile resolves suite dir",
    );
    require_text(&harness, "function fileExists(relPath) {", "fileExists helper");
    require_text(
        &harness,
        "return fs.existsSync(path.join(SUITE_DIR, relPath));",
        "fileExists resolves suite dir",
    );
    require_text(&harness, "function loadScript(relPath, sandbox) {", "loadScript helper");
    require_text(&harness, "var context = vm.createContext(sandbox);", "vm sandbox");
    require_text(
        &harness,
        "vm.runInContext(readFile(relPath), context, { filename: relPath });",
        "vm script execution",
    );
    require_text(&harness, "function finish() {", "finish helper");
    require_text(&harness, "process.exitCode = FAIL > 0 ? 1 : 0;", "failure exit code");
    require_text(&harness, "DOCS FIND/REPLACE OFFLINE RESULTS (#2485)", "report title");
    require_text(&harness, "module.exports = {", "harness exports");
}

#[test]
fn docs_find_harness_contract_covers_fixture_modules() {
    for rel in [
        "tests/webtest-docs-find/10_find.js",
        "tests/webtest-docs-find/20_replace_scopes.js",
        "tests/webtest-docs-nav/01_dom.js",
        "docs/modules/19_nav_core.js",
        "docs/modules/21_find_replace.js",
    ] {
        assert!(suite_exists(rel), "{rel} must exist");
    }
    let find = read("botui/ui/suite/tests/webtest-docs-find/10_find.js");
    require_text(&find, "var h = require(\"./00_harness\");", "find harness wiring");
    require_text(&find, "var SOURCE = \"docs/modules/21_find_replace.js\";", "source path");
    let scopes = read("botui/ui/suite/tests/webtest-docs-find/20_replace_scopes.js");
    require_text(
        &scopes,
        "var CORE = h.readFile(\"docs/modules/19_nav_core.js\");",
        "core module loaded",
    );
    require_text(
        &scopes,
        "var FIND = h.readFile(\"docs/modules/21_find_replace.js\");",
        "find module loaded",
    );
}
