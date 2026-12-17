//! Rust ports for pending BotUI regressions (batch 109).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/webtest-office-fidelity/65_collab_backoff.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/66_theme_single_owner.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/67_i18n_key_coverage.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/68_reflow_idle_budget.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/69_slides_route_contract.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/70_undo_route_wiring.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/71_reflow_root_causes.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/72_ai_endpoints.js
//!
//! The source assertions are ported directly with std/regex. The two
//! browser-module runtime tests in 69 are represented as shipped-source
//! contracts because this Rust port must not spawn Node or execute the JS VM;
//! that runtime gap is reported explicitly.

#[cfg(test)]
#[path = "ui_tests_batch_109/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_109/collab_backoff.rs"]
mod collab_backoff;

#[cfg(test)]
#[path = "ui_tests_batch_109/theme_single_owner.rs"]
mod theme_single_owner;

#[cfg(test)]
#[path = "ui_tests_batch_109/i18n_key_coverage.rs"]
mod i18n_key_coverage;

#[cfg(test)]
#[path = "ui_tests_batch_109/reflow_idle_budget.rs"]
mod reflow_idle_budget;

#[cfg(test)]
#[path = "ui_tests_batch_109/reflow_idle_checks.rs"]
mod reflow_idle_checks;

#[cfg(test)]
#[path = "ui_tests_batch_109/slides_route_contract.rs"]
mod slides_route_contract;

#[cfg(test)]
#[path = "ui_tests_batch_109/undo_route_wiring.rs"]
mod undo_route_wiring;

#[cfg(test)]
#[path = "ui_tests_batch_109/reflow_root_causes.rs"]
mod reflow_root_causes;

#[cfg(test)]
#[path = "ui_tests_batch_109/ai_endpoints.rs"]
mod ai_endpoints;

fn main() {
    println!(
        "ui-tests-batch-109 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-109"
    );
}
