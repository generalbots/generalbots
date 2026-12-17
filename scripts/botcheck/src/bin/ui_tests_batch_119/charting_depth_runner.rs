use super::support::{find_index, require_text, suite};

#[test]
fn charting_depth_runner_loads_harness_and_modules_in_order() {
    let runner = suite("tests/webtest-sheet-charting-depth.js");
    require_text(&runner, "\"use strict\";", "strict mode");
    require_text(
        &runner,
        "var harness = require(\"./webtest-sheet-charting-depth/00_harness\");",
        "runner loads harness",
    );
    let harness_at = find_index(&runner, "00_harness", "harness require");
    let types_at = find_index(&runner, "10_types_overlays", "types require");
    let ranges_at = find_index(&runner, "20_render_ranges", "ranges require");
    let deferred_at = find_index(&runner, "30_static_deferred", "deferred require");
    let finish_at = find_index(&runner, "harness.finish();", "finish call");
    assert!(harness_at < types_at, "harness before types");
    assert!(types_at < ranges_at, "types before ranges");
    assert!(ranges_at < deferred_at, "ranges before deferred");
    assert!(deferred_at < finish_at, "finish after all modules");
    for file in [
        "botui/ui/suite/tests/webtest-sheet-charting-depth/00_harness.js",
        "botui/ui/suite/tests/webtest-sheet-charting-depth/10_types_overlays.js",
        "botui/ui/suite/tests/webtest-sheet-charting-depth/20_render_ranges.js",
        "botui/ui/suite/tests/webtest-sheet-charting-depth/30_static_deferred.js",
    ] {
        let text = super::support::read(file);
        assert!(!text.is_empty(), "missing mapped test file {file}");
    }
}
