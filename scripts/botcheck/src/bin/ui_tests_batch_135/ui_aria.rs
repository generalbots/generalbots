use super::support::{exists, require_text, suite};

const ENTRY: &str = "tests/webtest-ui-aria.js";

#[test]
fn aria_entry_wires_harness_scan_assert_and_wcag() {
    let src = suite(ENTRY);
    for line in [
        r#"var harness = require("./webtest-ui-aria/00_harness");"#,
        r#"require("./webtest-ui-aria/10_scan");"#,
        r#"require("./webtest-ui-aria/20_assert");"#,
        r#"require("./webtest-ui-aria/30_wcag");"#,
        "harness.finish();",
    ] {
        require_text(&src, line, "aria entry wiring");
    }
    for rel in [
        "botui/ui/suite/tests/webtest-ui-aria/00_harness.js",
        "botui/ui/suite/tests/webtest-ui-aria/10_scan.js",
        "botui/ui/suite/tests/webtest-ui-aria/20_assert.js",
        "botui/ui/suite/tests/webtest-ui-aria/30_wcag.js",
    ] {
        assert!(exists(rel), "missing aria suite module {rel}");
    }
}

#[test]
fn aria_entry_modules_publish_expected_handoff_symbols() {
    let scan = suite("tests/webtest-ui-aria/10_scan.js");
    require_text(
        &scan,
        "module.exports = { metrics: metrics, RX: RX };",
        "scan publishes metrics and regexes",
    );
    let harness = suite("tests/webtest-ui-aria/00_harness.js");
    require_text(
        &harness,
        "function finish() {",
        "harness exports finish",
    );
    require_text(
        &harness,
        "if (!metrics) throw new Error(\"scanner did not publish metrics\");",
        "finish requires scanner metrics",
    );
    let assert_src = suite("tests/webtest-ui-aria/20_assert.js");
    require_text(
        &assert_src,
        "var metrics = require(\"./10_scan\").metrics;",
        "assert consumes scan metrics",
    );
}
