//! Rust port of botui/ui/suite/tests/webtest-slides-masters.js.
//! The entry script loads the shared masters harness, loads 10_masters.js and
//! calls harness.finish(). The 10_masters.js body is another pending line
//! (1002) and its runtime VM port is out of this batch's scope.

use super::support::{exists, find_index, require_text, suite};

const ENTRY: &str = "tests/webtest-slides-masters.js";
const HARNESS: &str = "tests/webtest-slides-masters/00_harness.js";
const MASTERS: &str = "tests/webtest-slides-masters/10_masters.js";

#[test]
fn masters_entry_loads_harness_and_suite_in_order() {
    assert!(
        exists("botui/ui/suite/tests/webtest-slides-masters.js"),
        "mapped JavaScript entry must exist"
    );
    let entry = suite(ENTRY);
    require_text(&entry, "\"use strict\";", "strict entry");
    require_text(
        &entry,
        "var harness = require(\"./webtest-slides-masters/00_harness\");",
        "entry loads shared harness",
    );
    require_text(
        &entry,
        "require(\"./webtest-slides-masters/10_masters\");",
        "entry loads masters suite",
    );
    require_text(&entry, "harness.finish();", "entry finishes harness");

    let harness_at = find_index(&entry, "00_harness", "harness require");
    let suite_at = find_index(&entry, "10_masters", "masters require");
    let finish_at = find_index(&entry, "harness.finish();", "finish call");
    assert!(harness_at < suite_at, "harness loads before masters suite");
    assert!(suite_at < finish_at, "finish runs after suite registers");

    for rel in [
        "botui/ui/suite/tests/webtest-slides-masters.js",
        "botui/ui/suite/tests/webtest-slides-masters/00_harness.js",
        "botui/ui/suite/tests/webtest-slides-masters/10_masters.js",
    ] {
        assert!(exists(rel), "mapped JavaScript test must exist: {rel}");
    }
    for rel in [HARNESS, MASTERS] {
        assert!(!suite(rel).is_empty(), "mapped suite is non-empty: {rel}");
    }
    require_text(
        &suite(HARNESS),
        "MODULE_RELS = [",
        "harness lists shipped masters modules",
    );
    require_text(
        &suite(MASTERS),
        "var gb = h.loadModules();",
        "suite loads modules through harness",
    );
}
