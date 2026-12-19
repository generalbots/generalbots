//! Converted feature test module (was `ui-tests-batch-109` / `src/bin/ui_tests_batch_109/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "collab_backoff.rs"]
pub mod collab_backoff;

#[cfg(test)]
#[path = "theme_single_owner.rs"]
pub mod theme_single_owner;

#[cfg(test)]
#[path = "i18n_key_coverage.rs"]
pub mod i18n_key_coverage;

#[cfg(test)]
#[path = "reflow_idle_budget.rs"]
pub mod reflow_idle_budget;

#[cfg(test)]
#[path = "reflow_idle_checks.rs"]
pub mod reflow_idle_checks;

#[cfg(test)]
#[path = "slides_route_contract.rs"]
pub mod slides_route_contract;

#[cfg(test)]
#[path = "undo_route_wiring.rs"]
pub mod undo_route_wiring;

#[cfg(test)]
#[path = "reflow_root_causes.rs"]
pub mod reflow_root_causes;

#[cfg(test)]
#[path = "ai_endpoints.rs"]
pub mod ai_endpoints;

