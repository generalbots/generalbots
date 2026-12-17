use super::support::{exists, read, require_match, require_text};

const HARNESS: &str = "botui/ui/suite/tests/webtest-sheet-a11y/00_harness.js";
const CHECKER: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/24_a11y_checker.js";

#[test]
fn a11y_harness_loads_checker_in_vm_sandbox_and_reports_exit_code() {
    let harness = read(HARNESS);
    assert!(exists(CHECKER), "checker module missing at {CHECKER}");
    require_text(&harness, "require(\"fs\")", "harness reads files");
    require_text(&harness, "require(\"path\")", "harness resolves suite paths");
    require_text(&harness, "require(\"vm\")", "harness runs the checker in vm");
    require_text(
        &harness,
        "var CHECKER_REL = \"sheet/js/modules-sheet-advanced/24_a11y_checker.js\";",
        "checker path constant",
    );
    require_text(
        &harness,
        "var sandbox = { window: {}, document: {}, console: { warn: function () {} } };",
        "window/document/console stubs",
    );
    require_text(
        &harness,
        "vm.runInContext(source, vm.createContext(sandbox), { filename: CHECKER_REL });",
        "checker executes in sandbox",
    );
    require_text(
        &harness,
        "return sandbox.window.SheetA11yChecker;",
        "loadChecker returns SheetA11yChecker",
    );
    for export in [
        "test: test",
        "assert: assert",
        "readFile: readFile",
        "loadChecker: loadChecker",
        "finish: finish",
        "SUITE_DIR: SUITE_DIR",
        "CHECKER_REL: CHECKER_REL",
    ] {
        require_text(&harness, export, &format!("harness exports {export}"));
    }
    require_text(&harness, "process.exitCode = FAIL > 0 ? 1 : 0;", "failures set exit code");
    require_text(&harness, "SHEET A11Y CHECKER \u{2014} OFFLINE TEST RESULTS", "report title");
    require_text(&harness, "MODE: runtime", "report mode line");
    require_text(&harness, "TOTAL: ", "report totals line");
    require_match(&harness, r"function test\(name, fn\)", "test harness records pass/fail");
    require_text(&harness, "RESULTS.push({ name: name, status: \"PASS\" });", "pass result kept");
    require_text(&harness, "status: \"FAIL\", error: e.message", "failure result kept");
}
