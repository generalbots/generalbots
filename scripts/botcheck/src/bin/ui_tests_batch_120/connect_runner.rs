//! Port of botui/ui/suite/tests/webtest-sheet-connect.js.
//! This line in pending.txt is the launcher; it wires the shared connect
//! harness plus three sub-suites and flushes results via harness.finish().

use super::support::{exists, find_index, read, require_match, require_text};

const RUNNER: &str = "botui/ui/suite/tests/webtest-sheet-connect.js";
const DIR: &str = "botui/ui/suite/tests/webtest-sheet-connect/";

#[test]
fn connect_runner_wires_harness_and_all_suites() {
    let runner = read(RUNNER);
    require_match(
        &runner,
        r#"var harness = require\("\./webtest-sheet-connect/00_harness"\);"#,
        "connect runner loads shared harness",
    );
    let markers = [
        "require(\"./webtest-sheet-connect/10_connect\");",
        "require(\"./webtest-sheet-connect/11_sheets_connect\");",
        "require(\"./webtest-sheet-connect/12_sheets_connect_more\");",
        "harness.finish();",
    ];
    let mut previous = find_index(
        &runner,
        "00_harness",
        "connect harness import",
    );
    for marker in markers {
        require_text(&runner, marker, "connect runner require");
        let at = find_index(&runner, marker, "connect runner marker");
        assert!(at > previous, "connect runner order violated at {marker}");
        previous = at;
    }
    assert_eq!(
        super::support::count_matches(&runner, "harness.finish();"),
        1,
        "connect runner flushes harness exactly once"
    );
}

#[test]
fn connect_runner_dependencies_exist() {
    for name in [
        "00_harness.js",
        "10_connect.js",
        "11_sheets_connect.js",
        "12_sheets_connect_more.js",
    ] {
        let rel = format!("{DIR}{name}");
        assert!(exists(&rel), "missing connect dependency {rel}");
    }
}
