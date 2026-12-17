//! Product checker existence guard extracted from the retired a11y harness port.

use super::support::exists;

const CHECKER: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/24_a11y_checker.js";

#[test]
fn a11y_harness_loads_shipped_checker_module() {
    assert!(exists(CHECKER), "checker module missing at {CHECKER}");
}
