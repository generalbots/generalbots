use super::support::{read, require_text, suite_exists};

#[test]
fn docs_forms_driver_runs_harness_and_three_suites() {
    let driver = read("botui/ui/suite/tests/webtest-docs-forms.js");
    require_text(&driver, "\"use strict\";", "strict driver");
    require_text(
        &driver,
        "var harness = require(\"./webtest-docs-forms/00_harness\");",
        "driver requires forms harness",
    );
    require_text(
        &driver,
        "require(\"./webtest-docs-forms/10_forms\");",
        "driver loads forms tests",
    );
    require_text(
        &driver,
        "require(\"./webtest-docs-forms/11_merge_protection\");",
        "driver loads merge/protection tests",
    );
    require_text(
        &driver,
        "require(\"./webtest-docs-forms/12_merge_dialog\");",
        "driver loads merge dialog tests",
    );
    require_text(&driver, "harness.finish();", "driver reports results");
    for rel in [
        "tests/webtest-docs-forms/00_harness.js",
        "tests/webtest-docs-forms/10_forms.js",
        "tests/webtest-docs-forms/11_merge_protection.js",
        "tests/webtest-docs-forms/12_merge_dialog.js",
    ] {
        assert!(suite_exists(rel), "{rel} must exist");
    }
}
