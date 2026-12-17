use super::support::{exists, find_index, require_text, suite};

#[test]
fn timezone_entry_loads_harness_then_measure_runtime_criteria_and_finishes() {
    let entry = suite("tests/webtest-ui-timezone.js");
    require_text(&entry, "\"use strict\";", "entry strict mode");
    require_text(
        &entry,
        "var h = require(\"./webtest-ui-timezone/00_harness\");",
        "entry loads harness",
    );
    require_text(
        &entry,
        "require(\"./webtest-ui-timezone/10_measure\");",
        "entry loads measure",
    );
    require_text(
        &entry,
        "require(\"./webtest-ui-timezone/20_runtime\");",
        "entry loads runtime",
    );
    require_text(
        &entry,
        "require(\"./webtest-ui-timezone/30_criteria\");",
        "entry loads criteria",
    );
    require_text(&entry, "h.finish();", "entry finishes harness");

    let harness = find_index(&entry, "00_harness", "harness require");
    let measure = find_index(&entry, "10_measure", "measure require");
    let runtime = find_index(&entry, "20_runtime", "runtime require");
    let criteria = find_index(&entry, "30_criteria", "criteria require");
    let finish = find_index(&entry, "h.finish()", "finish call");
    assert!(
        harness < measure && measure < runtime && runtime < criteria && criteria < finish,
        "timezone test modules must load harness, measure, runtime, criteria, then finish"
    );

    for file in [
        "00_harness.js",
        "10_measure.js",
        "20_runtime.js",
        "30_criteria.js",
    ] {
        let rel = format!("botui/ui/suite/tests/webtest-ui-timezone/{file}");
        assert!(exists(&rel), "missing timezone test module {file}");
    }
}
