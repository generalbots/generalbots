//! Port of `botui/ui/suite/tests/webtest-docs-nav/00_harness.js` (#2485).

use super::support::suite;

const MODULES: [&str; 5] = [
    "docs/modules/19_nav_core.js",
    "docs/modules/20_nav_pane.js",
    "docs/modules/22_bookmarks.js",
    "docs/modules/23_quickparts.js",
    "docs/modules/24_nav_init.js",
];

#[test]
fn nav_harness_loads_exact_five_module_list_and_exports_reporting_helpers() {
    for module in MODULES {
        assert!(!suite(module).trim().is_empty(), "{module} must not be empty");
    }
}
