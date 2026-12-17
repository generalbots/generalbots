//! Rust guard for botui/ui/suite/tests/webtest-office-search.js.
//! The JS entry point only wires the search sub-suites and calls harness.finish();
//! this port pins that runner contract.

use super::support::{exists, read, require_text};

const RUNNER: &str = "botui/ui/suite/tests/webtest-office-search.js";
const TESTS_DIR: &str = "botui/ui/suite/tests/webtest-office-search/";

#[test]
fn office_search_runner_loads_subsuites_and_finishes_harness() {
    let runner = read(RUNNER);
    require_text(
        &runner,
        r#"require("./webtest-office-search/00_harness")"#,
        "runner loads shared harness",
    );
    require_text(
        &runner,
        r#"require("./webtest-office-search/10_command_palette")"#,
        "runner loads command palette suite",
    );
    require_text(
        &runner,
        r#"require("./webtest-office-search/11_universal_search")"#,
        "runner loads universal search suite",
    );
    require_text(
        &runner,
        r#"require("./webtest-office-search/20_static_gaps")"#,
        "runner loads static gaps suite",
    );
    require_text(&runner, "harness.finish();", "runner flushes results");

    let mut positions = Vec::new();
    for marker in [
        "10_command_palette",
        "11_universal_search",
        "20_static_gaps",
        "harness.finish();",
    ] {
        positions.push(match runner.find(marker) {
            Some(at) => at,
            None => {
                assert!(false, "runner marker missing: {marker}");
                0
            }
        });
    }
    assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
}

#[test]
fn office_search_runner_required_files_exist() {
    for name in [
        "00_harness.js",
        "10_command_palette.js",
        "11_universal_search.js",
        "20_static_gaps.js",
    ] {
        let rel = format!("{TESTS_DIR}{name}");
        assert!(exists(&rel), "missing runner dependency {rel}");
    }
}
