//! Port of `botui/ui/suite/tests/webtest-docs-large.js` (entry file).

use super::support::{count_matches, read, require_text, suite};

#[test]
fn large_entry_loads_all_large_suites_and_finishes() {
    let entry = suite("tests/webtest-docs-large.js");
    require_text(
        &entry,
        r#"var harness = require("./webtest-docs-large/00_harness");"#,
        "entry loads the large-doc harness",
    );
    let required = [
        "./webtest-docs-large/01_dom",
        "./webtest-docs-large/02_fixture",
        "./webtest-docs-large/10_fixture_window",
        "./webtest-docs-large/11_save",
        "./webtest-docs-large/12_degradation_baseline",
        "./webtest-docs-large/13_inspector",
        "./webtest-docs-large/14_deferred",
        "./webtest-docs-virtualize/10_model",
    ];
    for path in required {
        let needle = format!("require(\"{path}\");");
        require_text(&entry, &needle, "large entry requires expected suite");
        let file_rel = format!("tests/{path}.js");
        let text = read(&format!("botui/ui/suite/{file_rel}"));
        assert!(!text.trim().is_empty(), "{file_rel} must not be empty");
    }
    require_text(&entry, "harness.finish();", "entry finishes the offline report");
    assert_eq!(count_matches(&entry, "require("), 9);
    assert_eq!(count_matches(&entry, "harness.finish();"), 1);
}
