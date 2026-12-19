//! Rust ports for pending BotUI regressions (batch 117).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/webtest-sales-route-contract.js
//!   - botui/ui/suite/tests/webtest-sanitize-xss.js
//!   - botui/ui/suite/tests/webtest-settings-agent-models-unlinked.js
//!   - botui/ui/suite/tests/webtest-settings-agent-models.js
//!   - botui/ui/suite/tests/webtest-settings-limits.js
//!   - botui/ui/suite/tests/webtest-settings-os-nav.js
//!   - botui/ui/suite/tests/webtest-settings-vibe-limits.js
//!   - botui/ui/suite/tests/webtest-sheet-a11y.js

#[cfg(test)]
#[path = "ui_tests_batch_117/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_117/sales_route_contract.rs"]
mod sales_route_contract;

#[cfg(test)]
#[path = "ui_tests_batch_117/sanitize_xss.rs"]
mod sanitize_xss;

#[cfg(test)]
#[path = "ui_tests_batch_117/settings_agent_models_unlinked.rs"]
mod settings_agent_models_unlinked;

#[cfg(test)]
#[path = "ui_tests_batch_117/settings_agent_models.rs"]
mod settings_agent_models;

#[cfg(test)]
#[path = "ui_tests_batch_117/settings_limits.rs"]
mod settings_limits;

#[cfg(test)]
#[path = "ui_tests_batch_117/settings_os_nav.rs"]
mod settings_os_nav;

#[cfg(test)]
#[path = "ui_tests_batch_117/settings_vibe_limits.rs"]
mod settings_vibe_limits;

#[cfg(test)]
#[path = "ui_tests_batch_117/sheet_a11y.rs"]
mod sheet_a11y;

fn main() {
    println!(
        "ui-tests-batch-117 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-117"
    );
}
