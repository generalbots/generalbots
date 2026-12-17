use super::support::{find_index, read, require_match, require_text, suite};

#[test]
fn sheet_charts_runner_loads_harness_and_chart_module_before_finish() {
    let runner = suite("tests/webtest-sheet-charts.js");
    require_text(&runner, "\"use strict\";", "strict entry");
    require_text(
        &runner,
        "var harness = require(\"./webtest-sheet-charts/00_harness\");",
        "runner loads harness",
    );
    require_text(
        &runner,
        "require(\"./webtest-sheet-charts/10_charts\");",
        "runner loads chart module",
    );
    require_text(&runner, "harness.finish();", "runner finishes harness");
    let harness_at = find_index(&runner, "00_harness", "harness require");
    let charts_at = find_index(&runner, "10_charts", "charts require");
    let finish_at = find_index(&runner, "harness.finish();", "finish call");
    assert!(harness_at < charts_at, "harness before charts");
    assert!(charts_at < finish_at, "charts before finish");
    for file in [
        "botui/ui/suite/tests/webtest-sheet-charts/00_harness.js",
        "botui/ui/suite/tests/webtest-sheet-charts/10_charts.js",
    ] {
        let text = read(file);
        assert!(!text.is_empty(), "missing mapped test file {file}");
    }
    require_text(
        &suite("tests/webtest-sheet-charts/00_harness.js"),
        "process.exitCode = FAIL > 0 ? 1 : 0",
        "FAIL produces non-zero exit code",
    );
    require_match(
        &suite("tests/webtest-sheet-charts/00_harness.js"),
        r"function loadModules\(\)",
        "harness loads shipped charting modules",
    );
}
