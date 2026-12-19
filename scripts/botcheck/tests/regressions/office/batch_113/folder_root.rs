//! Converted feature test module (was `ui-tests-batch-113` / `src/bin/ui_tests_batch_113/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "designer_reopen.rs"]
pub mod designer_reopen;

#[cfg(test)]
#[path = "designer_reopen_behavior.rs"]
pub mod designer_reopen_behavior;

#[cfg(test)]
#[path = "browser_toolbar_resolve.rs"]
pub mod browser_toolbar_resolve;

#[cfg(test)]
#[path = "browser_toolbar_behavior.rs"]
pub mod browser_toolbar_behavior;

#[cfg(test)]
#[path = "integrations_connections.rs"]
pub mod integrations_connections;

#[cfg(test)]
#[path = "integrations_connections_behavior.rs"]
pub mod integrations_connections_behavior;

#[cfg(test)]
#[path = "monitoring_partials_route.rs"]
pub mod monitoring_partials_route;

#[cfg(test)]
#[path = "office_large_harness.rs"]
pub mod office_large_harness;

#[cfg(test)]
#[path = "office_large_matrix.rs"]
pub mod office_large_matrix;

#[cfg(test)]
#[path = "office_large_docs.rs"]
pub mod office_large_docs;

