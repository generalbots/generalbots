//! Product-source check retained from
//! `botui/ui/suite/tests/webtest-docs-review/00_harness.js`.

use super::support::suite;

const MODULES: &[&str] = &[
    "docs/modules/08_comments.js",
    "docs/modules/11_history_server.js",
    "docs/modules/49_review_state.js",
    "docs/modules/50_review_model.js",
    "docs/modules/51_review_marks.js",
    "docs/modules/52_review_comments.js",
    "docs/modules/53_review_compare.js",
    "docs/modules/54_review_dashboard.js",
    "docs/modules/55_review_permissions.js",
    "docs/modules/56_review_dialogs.js",
    "docs/modules/57_review_init.js",
];

#[test]
fn review_shipped_modules_are_present() {
    for module in MODULES {
        let source = suite(module);
        assert!(!source.trim().is_empty(), "{module} must be shipped");
    }
}
