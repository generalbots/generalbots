//! Port of `botui/ui/suite/tests/webtest-slides-anim.js`.

use super::support::{exists, find_index, require_text, suite};

#[test]
fn anim_entry_loads_harness_and_two_suites_in_order() {
    let entry = suite("tests/webtest-slides-anim.js");
    require_text(&entry, "\"use strict\";", "strict entry");
    require_text(
        &entry,
        "var harness = require(\"./webtest-slides-anim/00_harness\");",
        "entry loads anim harness",
    );
    require_text(
        &entry,
        "require(\"./webtest-slides-anim/10_anim\");",
        "entry loads base animation suite",
    );
    require_text(
        &entry,
        "require(\"./webtest-slides-anim/11_anim_more\");",
        "entry loads expanded animation suite",
    );
    require_text(&entry, "harness.finish();", "entry finishes harness");
    let harness_at = find_index(&entry, "00_harness", "harness require");
    let first_at = find_index(&entry, "10_anim", "base suite require");
    let more_at = find_index(&entry, "11_anim_more", "expanded suite require");
    let finish_at = find_index(&entry, "harness.finish();", "finish call");
    assert!(harness_at < first_at, "harness loads before base suite");
    assert!(first_at < more_at, "base suite registers before expanded suite");
    assert!(more_at < finish_at, "finish runs after both suites register");
    for rel in [
        "botui/ui/suite/tests/webtest-slides-anim.js",
        "botui/ui/suite/tests/webtest-slides-anim/00_harness.js",
        "botui/ui/suite/tests/webtest-slides-anim/10_anim.js",
        "botui/ui/suite/tests/webtest-slides-anim/11_anim_more.js",
    ] {
        assert!(exists(rel), "mapped animation test file exists: {rel}");
    }
}
