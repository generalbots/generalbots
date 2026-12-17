//! Rust port of `botui/ui/suite/tests/webtest-slides-outline.js`.

use super::support::{exists, find_index, require_text, suite};

#[test]
fn slides_outline_entry_loads_all_required_suites_and_finishes() {
    let entry = suite("tests/webtest-slides-outline.js");
    require_text(&entry, "\"use strict\";", "strict entry");
    require_text(
        &entry,
        "var harness = require(\"./webtest-slides-outline/00_harness\");",
        "loads outline harness",
    );
    require_text(&entry, "require(\"./webtest-slides-outline/10_outline\");", "loads outline tests");
    require_text(&entry, "require(\"./webtest-slides-outline/11_find_sections\");", "loads find sections tests");
    require_text(&entry, "require(\"./webtest-slides-outline/12_notes_a11y\");", "loads notes a11y tests");
    require_text(&entry, "harness.finish();", "finishes harness");
    let harness_at = find_index(&entry, "00_harness", "harness require");
    let outline_at = find_index(&entry, "10_outline", "outline require");
    let sections_at = find_index(&entry, "11_find_sections", "sections require");
    let notes_at = find_index(&entry, "12_notes_a11y", "notes require");
    let finish_at = find_index(&entry, "harness.finish();", "finish call");
    assert!(harness_at < outline_at, "harness loads before outline suite");
    assert!(outline_at < sections_at, "outline before find_sections");
    assert!(sections_at < notes_at, "find_sections before notes_a11y");
    assert!(notes_at < finish_at, "finish runs last");
    for rel in [
        "botui/ui/suite/tests/webtest-slides-outline.js",
        "botui/ui/suite/tests/webtest-slides-outline/00_harness.js",
        "botui/ui/suite/tests/webtest-slides-outline/10_outline.js",
        "botui/ui/suite/tests/webtest-slides-outline/11_find_sections.js",
        "botui/ui/suite/tests/webtest-slides-outline/12_notes_a11y.js",
        "botui/ui/suite/tests/webtest-slides-outline/00_dom.js",
    ] {
        assert!(exists(rel), "mapped slides-outline file exists: {rel}");
    }
}
