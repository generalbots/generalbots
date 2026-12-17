//! Port of `botui/ui/suite/tests/webtest-docs-review.js` (entry file).

use super::support::{count_matches, require_text, suite};

#[test]
fn review_entry_loads_harness_and_both_review_suites() {
    let entry = suite("tests/webtest-docs-review.js");
    require_text(&entry, "\"use strict\";", "strict entry");
    require_text(
        &entry,
        r#"var harness = require("./webtest-docs-review/00_harness");"#,
        "entry loads review harness",
    );
    require_text(
        &entry,
        r#"require("./webtest-docs-review/10_review");"#,
        "entry loads review core suite",
    );
    require_text(
        &entry,
        r#"require("./webtest-docs-review/11_review_deferred");"#,
        "entry loads deferred review suite",
    );
    require_text(&entry, "harness.report();", "entry reports offline results");
    assert_eq!(count_matches(&entry, "require("), 3);
    assert_eq!(count_matches(&entry, "harness.report();"), 1);

    let core = suite("tests/webtest-docs-review/10_review.js");
    let deferred = suite("tests/webtest-docs-review/11_review_deferred.js");
    for (name, text) in [("10_review.js", &core), ("11_review_deferred.js", &deferred)] {
        require_text(text, r#"var h = require("./00_harness");"#, name);
        require_text(text, "test(\"RUNTIME #2425:", name);
        assert!(text.lines().any(|line| line.starts_with("test(")), "{name} defines tests");
    }
    require_text(&deferred, "test(\"STATIC #3209:", "deferred has server persistence static test");
    require_text(&deferred, "test(\"STATIC #2425:", "deferred has static regression tests");
}
