//! Product module checks carried over from the retired JavaScript VM sandbox
//! fixture. Rust cannot execute that sandbox, but verifies the modules it
//! loaded exist and stay non-empty.

use super::support::{exists, suite};

const MODULES: &[&str] = &[
    "slides/modules/01_state.js",
    "slides/modules/13_delta.js",
];

#[test]
fn sandbox_loads_shipped_state_and_delta_modules() {
    assert_eq!(MODULES.len(), 2, "sandbox loads two modules");
    for rel in MODULES {
        assert!(exists(&format!("botui/ui/suite/{rel}")), "sandbox module exists: {rel}");
        assert!(
            !suite(rel).is_empty(),
            "sandbox module is non-empty: {rel}"
        );
    }
}
