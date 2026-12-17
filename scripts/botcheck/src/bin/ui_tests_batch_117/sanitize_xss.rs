use super::support::{exists, find_index, read, require_text};

const WRAPPER: &str = "botui/ui/suite/tests/webtest-sanitize-xss.js";
const HARNESS: &str = "botui/ui/suite/tests/webtest-gb7/00_harness.js";
const SUBTEST: &str = "botui/ui/suite/tests/webtest-gb7/55_sanitize_xss.js";

#[test]
fn sanitize_xss_wrapper_delegates_to_gb7_harness_and_suite() {
    let wrapper = read(WRAPPER);
    require_text(
        &wrapper,
        "const harness = require(\"./webtest-gb7/00_harness\");",
        "wrapper loads the gb7 harness",
    );
    require_text(
        &wrapper,
        "require(\"./webtest-gb7/55_sanitize_xss\");",
        "wrapper loads the sanitizer XSS suite",
    );
    require_text(&wrapper, "harness.finish();", "wrapper finishes the harness");
    assert!(exists(HARNESS), "missing gb7 harness source");
    assert!(exists(SUBTEST), "missing sanitizer XSS suite source");

    let harness_pos = find_index(&wrapper, "./webtest-gb7/00_harness", "harness require");
    let subtest_pos = find_index(&wrapper, "./webtest-gb7/55_sanitize_xss", "subtest require");
    let finish_pos = find_index(&wrapper, "harness.finish();", "finish call");
    assert!(
        harness_pos < subtest_pos && subtest_pos < finish_pos,
        "wrapper order must be harness, subtest, finish"
    );

    let harness = read(HARNESS);
    for export in ["test,", "assert,", "readFile,", "loadScript,", "finish,"] {
        require_text(&harness, export, "gb7 harness export used by the suite");
    }
    require_text(&harness, "module.exports = {", "gb7 harness exports table");

    let subtest = read(SUBTEST);
    for title in [
        "SANITIZE #2743: version and checksum manifest match the shipped sanitizer",
        "SANITIZE #2743: every XSS/mXSS corpus payload is rejected by the policy",
        "SANITIZE #2743: dangerous schemes are blocked and feature schemes survive",
        "SANITIZE #2743: namespace confusion is rejected, inert text is preserved",
        "SANITIZE #2743: parse/serialize fixed point and fail-closed are present",
        "SANITIZE #2743: every innerHTML sink uses the shared sanitizer",
        "SIZE #2743: touched sanitizer files stay under the 450-line limit",
    ] {
        require_text(&subtest, title, "delegated sanitizer suite test");
    }
}
