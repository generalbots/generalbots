use super::support::{exists, find_index, read, require_text};

const WRAPPER: &str = "botui/ui/suite/tests/webtest-sheet-a11y.js";
const HARNESS: &str = "botui/ui/suite/tests/webtest-sheet-a11y/00_harness.js";
const SUBTEST: &str = "botui/ui/suite/tests/webtest-sheet-a11y/10_checker.js";
const CHECKER: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/24_a11y_checker.js";

#[test]
fn sheet_a11y_wrapper_delegates_to_harness_and_checker_suite() {
    let wrapper = read(WRAPPER);
    require_text(
        &wrapper,
        "var harness = require(\"./webtest-sheet-a11y/00_harness\");",
        "wrapper loads the sheet a11y harness",
    );
    require_text(
        &wrapper,
        "require(\"./webtest-sheet-a11y/10_checker\");",
        "wrapper loads the sheet a11y checker suite",
    );
    require_text(&wrapper, "harness.finish();", "wrapper finishes the harness");
    assert!(exists(HARNESS), "missing sheet a11y harness source");
    assert!(exists(SUBTEST), "missing sheet a11y checker suite source");

    let harness_pos = find_index(&wrapper, "./webtest-sheet-a11y/00_harness", "harness require");
    let subtest_pos = find_index(&wrapper, "./webtest-sheet-a11y/10_checker", "subtest require");
    let finish_pos = find_index(&wrapper, "harness.finish();", "finish call");
    assert!(
        harness_pos < subtest_pos && subtest_pos < finish_pos,
        "wrapper order must be harness, subtest, finish"
    );

    let harness = read(HARNESS);
    for export in [
        "test: test,",
        "assert: assert,",
        "readFile: readFile,",
        "loadChecker: loadChecker,",
        "finish: finish,",
    ] {
        require_text(&harness, export, "sheet a11y harness export");
    }
    require_text(
        &harness,
        "var CHECKER_REL = \"sheet/js/modules-sheet-advanced/24_a11y_checker.js\";",
        "harness points at the shipped a11y checker",
    );
    assert!(exists(CHECKER), "missing sheet a11y checker source");

    let subtest = read(SUBTEST);
    require_text(&subtest, "checker.collectFindings", "checker suite calls collectFindings");
    require_text(
        &subtest,
        "[UAT:SHEET-09] merged range is listed with sheet name and A1 address",
        "checker suite covers the merged range UAT case",
    );
    let checker = read(CHECKER);
    require_text(&checker, "window.SheetA11yChecker = {", "checker publishes its namespace");
    require_text(&checker, "collectFindings: collectFindings,", "checker exports collectFindings");
}
