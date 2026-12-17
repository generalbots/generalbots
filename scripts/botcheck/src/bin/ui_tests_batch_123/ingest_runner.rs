use super::support::{exists, find_index, read, require_text};

const RUNNER: &str = "botui/ui/suite/tests/webtest-sheet-ingest.js";
const DIR: &str = "botui/ui/suite/tests/webtest-sheet-ingest/";

#[test]
fn ingest_runner_wires_harness_and_three_suites_in_order() {
    let runner = read(RUNNER);
    let markers = [
        "var harness = require(\"./webtest-sheet-ingest/00_harness\");",
        "require(\"./webtest-sheet-ingest/10_sim_cells\");",
        "require(\"./webtest-sheet-ingest/11_preview_map\");",
        "require(\"./webtest-sheet-ingest/12_review_batch_policy\");",
        "harness.finish();",
    ];
    let mut previous = 0usize;
    for marker in markers {
        require_text(&runner, marker, "ingest runner wiring");
        let at = find_index(&runner, marker, "ingest runner marker");
        if previous > 0 {
            assert!(at > previous, "ingest runner marker out of order: {marker}");
        }
        previous = at;
    }
    assert_eq!(
        super::support::count_matches(&runner, "harness.finish();"),
        1,
        "ingest runner flushes exactly once"
    );
}

#[test]
fn ingest_runner_dependencies_exist() {
    for name in [
        "00_harness.js",
        "10_sim_cells.js",
        "11_preview_map.js",
        "12_review_batch_policy.js",
    ] {
        let rel = format!("{DIR}{name}");
        assert!(exists(&rel), "missing ingest dependency {rel}");
    }
}
