use super::support::{exists, require_text, suite};

#[test]
fn layout_runner_and_harness_contract() {
    let runner_path = "botui/ui/suite/tests/webtest-docs-layout.js";
    let harness_path = "botui/ui/suite/tests/webtest-docs-layout/00_harness.js";
    let layout_path = "botui/ui/suite/tests/webtest-docs-layout/10_layout.js";
    assert!(exists(runner_path), "layout runner exists");
    assert!(exists(harness_path), "layout harness exists");
    assert!(exists(layout_path), "layout test body exists");

    let runner = suite("tests/webtest-docs-layout.js");
    require_text(
        &runner,
        "var harness = require(\"./webtest-docs-layout/00_harness\");",
        "runner loads layout harness",
    );
    require_text(
        &runner,
        "require(\"./webtest-docs-layout/10_layout\");",
        "runner loads layout tests",
    );
    require_text(&runner, "harness.finish();", "runner reports results");

    let harness = suite("tests/webtest-docs-layout/00_harness.js");
    require_text(&harness, "var fs = require(\"fs\");", "harness reads files");
    require_text(&harness, "var path = require(\"path\");", "harness resolves paths");
    require_text(&harness, "var vm = require(\"vm\");", "harness loads scripts in vm");
    require_text(&harness, "var SUITE_DIR = path.resolve(__dirname, \"..\", \"..\");", "suite dir");
    require_text(&harness, "function test(name, fn) {", "test runner registered");
    require_text(&harness, "PASS++;", "pass counter");
    require_text(&harness, "FAIL++;", "fail counter");
    require_text(&harness, "process.exitCode = FAIL > 0 ? 1 : 0;", "exit code reflects failures");
    require_text(&harness, "vm.createContext(sandbox)", "sandbox context created");
    require_text(&harness, "vm.runInContext(readFile(relPath), context, { filename: relPath });", "modules executed");
    require_text(&harness, "module.exports = {", "harness exports helpers");
    for name in [
        "test",
        "assert",
        "readFile",
        "fileExists",
        "loadScript",
        "loadModules",
        "deepEqual",
        "log",
        "finish",
    ] {
        require_text(&harness, &format!("  {name},"), &format!("harness exports {name}"));
    }
    require_text(
        &harness,
        "DOCS LAYOUT/PAGINATION OFFLINE RESULTS (#2424)",
        "layout report title",
    );
    let body = suite("tests/webtest-docs-layout/10_layout.js");
    require_text(
        &body,
        "var h = require(\"./00_harness\");",
        "layout body loads same harness",
    );
    require_text(&body, "var loadModules = h.loadModules;", "layout body uses harness loader");
}
