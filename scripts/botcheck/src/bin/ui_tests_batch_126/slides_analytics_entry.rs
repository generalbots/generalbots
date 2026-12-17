//! Port of `botui/ui/suite/tests/webtest-slides-analytics.js`.

use super::support::{exists, find_index, require_text, suite};

#[test]
fn analytics_entry_loads_harness_and_suite_in_order() {
    let entry = suite("tests/webtest-slides-analytics.js");
    require_text(&entry, "\"use strict\";", "strict entry");
    require_text(
        &entry,
        "var harness = require(\"./webtest-slides-analytics/00_harness\");",
        "entry loads analytics harness",
    );
    require_text(
        &entry,
        "require(\"./webtest-slides-analytics/10_analytics\");",
        "entry loads analytics assertions",
    );
    require_text(&entry, "harness.finish();", "entry finishes harness");
    let harness_at = find_index(&entry, "00_harness", "harness require");
    let body_at = find_index(&entry, "10_analytics", "body require");
    let finish_at = find_index(&entry, "harness.finish();", "finish call");
    assert!(harness_at < body_at, "harness loads before the suite body");
    assert!(body_at < finish_at, "finish runs after the suite registers");
    for rel in [
        "botui/ui/suite/tests/webtest-slides-analytics.js",
        "botui/ui/suite/tests/webtest-slides-analytics/00_harness.js",
        "botui/ui/suite/tests/webtest-slides-analytics/10_analytics.js",
    ] {
        assert!(exists(rel), "mapped analytics test file exists: {rel}");
    }
}
