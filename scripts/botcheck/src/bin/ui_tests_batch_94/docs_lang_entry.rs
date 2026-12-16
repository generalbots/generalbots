//! Port of `botui/ui/suite/tests/webtest-docs-lang.js` (entry file).

use super::support::{count_matches, require_text, suite};

#[test]
fn lang_entry_loads_harness_language_suite_and_finishes() {
    let entry = suite("tests/webtest-docs-lang.js");
    let harness = suite("tests/webtest-docs-lang/00_harness.js");
    let tests = suite("tests/webtest-docs-lang/10_lang.js");

    require_text(
        &entry,
        r#"var harness = require("./webtest-docs-lang/00_harness");"#,
        "entry loads the language harness",
    );
    require_text(
        &entry,
        r#"require("./webtest-docs-lang/10_lang");"#,
        "entry loads the language test module",
    );
    require_text(&entry, "harness.finish();", "entry finishes the offline report");
    assert_eq!(count_matches(&entry, "require("), 2);
    assert_eq!(count_matches(&entry, "harness.finish();"), 1);

    require_text(&harness, "DOCS LANGUAGE HELPERS OFFLINE RESULTS (#2484)", "lang report title");
    require_text(&tests, r#"var h = require("./00_harness");"#, "lang tests use shared harness");
    require_text(&tests, "function fixture()", "lang fixture loader present");
    assert_eq!(tests.lines().filter(|line| line.starts_with("test(")).count(), 30);
    assert_eq!(count_matches(&harness, "harness.finish"), 0);
}
