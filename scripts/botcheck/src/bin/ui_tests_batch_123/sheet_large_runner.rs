use super::support::{exists, find_index, read, require_text};

const RUNNER: &str = "botui/ui/suite/tests/webtest-sheet-large.js";
const DIR: &str = "botui/ui/suite/tests/webtest-sheet-large/";

#[test]
fn sheet_large_runner_wires_harness_and_four_suites_in_order() {
    let runner = read(RUNNER);
    let markers = [
        "var harness = require(\"./webtest-sheet-large/00_harness\");",
        "require(\"./webtest-sheet-large/10_measure_js\");",
        "require(\"./webtest-sheet-large/11_measure_rust\");",
        "require(\"./webtest-sheet-large/20_criteria\");",
        "require(\"./webtest-sheet-large/30_vm\");",
        "harness.finish();",
    ];
    let mut previous = find_index(&runner, markers[0], "sheet-large runner harness");
    for marker in &markers[1..] {
        require_text(&runner, marker, "sheet-large runner wiring");
        let at = find_index(&runner, marker, "sheet-large runner marker");
        assert!(at > previous, "sheet-large runner marker out of order: {marker}");
        previous = at;
    }
    assert_eq!(
        super::support::count_matches(&runner, "harness.finish();"),
        1,
        "sheet-large runner flushes exactly once"
    );
}

#[test]
fn sheet_large_runner_dependencies_exist() {
    for name in [
        "00_harness.js",
        "10_measure_js.js",
        "11_measure_rust.js",
        "20_criteria.js",
        "30_vm.js",
    ] {
        let rel = format!("{DIR}{name}");
        assert!(exists(&rel), "missing sheet-large dependency {rel}");
    }
}
