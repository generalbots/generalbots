//! Rust port of botui/ui/suite/tests/webtest-slides-chart.js.
//! Entry-point wiring for the chart harness and runtime suite.

use super::support::{exists, find_index, require_text, suite};

const ENTRY: &str = "tests/webtest-slides-chart.js";
const HARNESS: &str = "tests/webtest-slides-chart/00_harness.js";
const RUNTIME: &str = "tests/webtest-slides-chart/10_chart.js";

#[test]
fn chart_entry_loads_harness_then_runtime_and_finishes() {
    let entry = suite(ENTRY);
    require_text(&entry, "\"use strict\";", "strict entry");
    require_text(
        &entry,
        "var harness = require(\"./webtest-slides-chart/00_harness\");",
        "entry loads chart harness",
    );
    require_text(
        &entry,
        "require(\"./webtest-slides-chart/10_chart\");",
        "entry loads chart runtime suite",
    );
    require_text(&entry, "harness.finish();", "entry finishes harness");

    let harness_at = find_index(&entry, "00_harness", "harness require");
    let runtime_at = find_index(&entry, "10_chart", "runtime require");
    let finish_at = find_index(&entry, "harness.finish();", "finish call");
    assert!(harness_at < runtime_at, "harness loads before runtime suite");
    assert!(runtime_at < finish_at, "finish runs after runtime registration");

    for rel in [
        "botui/ui/suite/tests/webtest-slides-chart.js",
        "botui/ui/suite/tests/webtest-slides-chart/00_harness.js",
        "botui/ui/suite/tests/webtest-slides-chart/10_chart.js",
    ] {
        assert!(exists(rel), "mapped JavaScript test must exist: {rel}");
    }
    for rel in [HARNESS, RUNTIME] {
        assert!(!suite(rel).is_empty(), "mapped suite is non-empty: {rel}");
    }
}
