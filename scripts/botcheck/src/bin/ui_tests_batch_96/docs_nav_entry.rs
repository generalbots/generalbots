//! Port of `botui/ui/suite/tests/webtest-docs-nav.js` (entry file, #2485).

use super::support::{count_matches, require_text, suite};

#[test]
fn nav_entry_loads_harness_runtime_deferred_and_doc_list_suites_and_finishes() {
    let entry = suite("tests/webtest-docs-nav.js");
    let harness = suite("tests/webtest-docs-nav/00_harness.js");
    let runtime = suite("tests/webtest-docs-nav/10_nav_runtime.js");
    let deferred = suite("tests/webtest-docs-nav/11_nav_deferred.js");

    require_text(&entry, r#"var harness = require("./webtest-docs-nav/00_harness");"#, "entry loads harness");
    require_text(&entry, r#"require("./webtest-docs-nav/10_nav_runtime");"#, "entry loads runtime tests");
    require_text(&entry, r#"require("./webtest-docs-nav/11_nav_deferred");"#, "entry loads deferred tests");
    require_text(&entry, r#"require("./webtest-docs-nav/12_doc_list_open");"#, "entry loads doc-list-open tests");
    require_text(&entry, "harness.finish();", "entry finishes offline report");
    assert_eq!(count_matches(&entry, "require("), 4);
    assert_eq!(count_matches(&entry, "harness.finish();"), 1);

    require_text(&harness, "DOCS NAV / QUICK PARTS OFFLINE RESULTS (#2485)", "nav report title");
    require_text(&runtime, r#"var h = require("./00_harness");"#, "runtime tests use shared harness");
    require_text(&deferred, r#"var h = require("./00_harness");"#, "deferred tests use shared harness");
    assert_eq!(runtime.lines().filter(|line| line.starts_with("test(")).count(), 15);
    assert_eq!(deferred.lines().filter(|line| line.starts_with("test(")).count(), 14);
}
