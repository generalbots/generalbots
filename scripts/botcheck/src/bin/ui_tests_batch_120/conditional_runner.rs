//! Port of botui/ui/suite/tests/webtest-sheet-conditional.js.
//! The entry point wires four sub-suites into the async harness and flushes
//! pending promises through harness.finish().

use super::support::{exists, find_index, read, require_text};

const RUNNER: &str = "botui/ui/suite/tests/webtest-sheet-conditional.js";
const DIR: &str = "botui/ui/suite/tests/webtest-sheet-conditional/";

#[test]
fn conditional_runner_loads_harness_and_three_suites_in_order() {
    let runner = read(RUNNER);
    let markers = [
        "var harness = require(\"./webtest-sheet-conditional/00_harness\");",
        "require(\"./webtest-sheet-conditional/10_conditional\");",
        "require(\"./webtest-sheet-conditional/11_conditional_render\");",
        "require(\"./webtest-sheet-conditional/12_conditional_static\");",
        "harness.finish();",
    ];
    let mut previous = 0usize;
    for marker in markers {
        require_text(&runner, marker, "conditional runner wiring");
        let at = find_index(&runner, marker, "conditional runner marker");
        assert!(at >= previous, "runner marker out of order: {marker}");
        previous = at;
    }
}

#[test]
fn conditional_runner_dependencies_exist() {
    for name in [
        "00_harness.js",
        "10_conditional.js",
        "11_conditional_render.js",
        "12_conditional_static.js",
    ] {
        let rel = format!("{DIR}{name}");
        assert!(exists(&rel), "missing conditional dependency {rel}");
    }
}
