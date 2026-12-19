//! Port of `botui/ui/suite/tests/webtest-docs-large/02_fixture.js`.
//!
//! The retired JavaScript fixture helper listed the shipped large-document
//! modules it loaded into a sandbox. This port keeps the product contract:
//! every listed module is shipped and appears in the same order in docs.html.

use super::support::{require_text, suite};

const MODULES: &[&str] = &[
    "docs/modules/84_large_state.js",
    "docs/modules/85_large_fixture.js",
    "docs/modules/86_large_window.js",
    "docs/modules/87_large_save.js",
    "docs/modules/88_large_degradation.js",
    "docs/modules/89_large_baseline.js",
    "docs/modules/90_large_inspector.js",
    "docs/modules/91_large_init.js",
];

#[test]
fn large_fixture_loads_exact_shipped_module_list() {
    let html = suite("docs/docs.html");
    let mut previous: Option<usize> = None;
    for module in MODULES {
        let text = suite(module);
        assert!(!text.trim().is_empty(), "{module} must not be empty");
        let tag = format!("/suite/{module}");
        require_text(&html, &tag, "docs.html loads large-document module");
        let index = match html.find(&tag) {
            Some(value) => value,
            None => {
                assert!(false, "docs.html missing {tag}");
                return;
            }
        };
        if let Some(before) = previous {
            assert!(index > before, "{module} loaded in shipped order");
        }
        previous = Some(index);
    }
}
