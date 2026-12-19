//! Rust ports for pending BotUI regressions (batch 113).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/webtest-office-fidelity/96_designer_reopen.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/97_browser_toolbar_resolve.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/98_integrations_connections_guards.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/99_monitoring_partials_route.js
//!   - botui/ui/suite/tests/webtest-office-large.js
//!   - botui/ui/suite/tests/webtest-office-large/00_harness.js
//!   - botui/ui/suite/tests/webtest-office-large/01_matrix.js
//!   - botui/ui/suite/tests/webtest-office-large/10_docs.js

#[cfg(test)]
#[path = "ui_tests_batch_113/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_113/designer_reopen.rs"]
mod designer_reopen;

#[cfg(test)]
#[path = "ui_tests_batch_113/designer_reopen_behavior.rs"]
mod designer_reopen_behavior;

#[cfg(test)]
#[path = "ui_tests_batch_113/browser_toolbar_resolve.rs"]
mod browser_toolbar_resolve;

#[cfg(test)]
#[path = "ui_tests_batch_113/browser_toolbar_behavior.rs"]
mod browser_toolbar_behavior;

#[cfg(test)]
#[path = "ui_tests_batch_113/integrations_connections.rs"]
mod integrations_connections;

#[cfg(test)]
#[path = "ui_tests_batch_113/integrations_connections_behavior.rs"]
mod integrations_connections_behavior;

#[cfg(test)]
#[path = "ui_tests_batch_113/monitoring_partials_route.rs"]
mod monitoring_partials_route;

#[cfg(test)]
#[path = "ui_tests_batch_113/office_large_harness.rs"]
mod office_large_harness;

#[cfg(test)]
#[path = "ui_tests_batch_113/office_large_matrix.rs"]
mod office_large_matrix;

#[cfg(test)]
#[path = "ui_tests_batch_113/office_large_docs.rs"]
mod office_large_docs;

fn main() {
    println!(
        "ui-tests-batch-113 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-113"
    );
}
