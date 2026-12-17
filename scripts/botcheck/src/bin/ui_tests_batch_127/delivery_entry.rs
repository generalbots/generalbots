//! Rust port of botui/ui/suite/tests/webtest-slides-delivery.js.
//! Entry-point wiring for the delivery harness and runtime suite.

use super::support::{exists, find_index, require_text, suite};

const ENTRY: &str = "tests/webtest-slides-delivery.js";
const HARNESS: &str = "tests/webtest-slides-delivery/00_harness.js";
const RUNTIME: &str = "tests/webtest-slides-delivery/10_delivery.js";

#[test]
fn delivery_entry_loads_harness_then_runtime_and_finishes() {
    let entry = suite(ENTRY);
    require_text(&entry, "\"use strict\";", "strict entry");
    require_text(
        &entry,
        "var harness = require(\"./webtest-slides-delivery/00_harness\");",
        "entry loads delivery harness",
    );
    require_text(
        &entry,
        "require(\"./webtest-slides-delivery/10_delivery\");",
        "entry loads delivery runtime suite",
    );
    require_text(&entry, "harness.finish();", "entry finishes harness");

    let harness_at = find_index(&entry, "00_harness", "harness require");
    let runtime_at = find_index(&entry, "10_delivery", "runtime require");
    let finish_at = find_index(&entry, "harness.finish();", "finish call");
    assert!(harness_at < runtime_at, "harness loads before runtime suite");
    assert!(runtime_at < finish_at, "finish runs after runtime registration");

    for rel in [
        "botui/ui/suite/tests/webtest-slides-delivery.js",
        "botui/ui/suite/tests/webtest-slides-delivery/00_harness.js",
        "botui/ui/suite/tests/webtest-slides-delivery/10_delivery.js",
    ] {
        assert!(exists(rel), "mapped JavaScript test must exist: {rel}");
    }
    for rel in [HARNESS, RUNTIME] {
        assert!(!suite(rel).is_empty(), "mapped suite is non-empty: {rel}");
    }
}
