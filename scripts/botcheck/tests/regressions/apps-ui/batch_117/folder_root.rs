//! Converted feature test module (was `ui-tests-batch-117` / `src/bin/ui_tests_batch_117/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "sales_route_contract.rs"]
pub mod sales_route_contract;

#[cfg(test)]
#[path = "sanitize_xss.rs"]
pub mod sanitize_xss;

#[cfg(test)]
#[path = "settings_agent_models_unlinked.rs"]
pub mod settings_agent_models_unlinked;

#[cfg(test)]
#[path = "settings_agent_models.rs"]
pub mod settings_agent_models;

#[cfg(test)]
#[path = "settings_limits.rs"]
pub mod settings_limits;

#[cfg(test)]
#[path = "settings_os_nav.rs"]
pub mod settings_os_nav;

#[cfg(test)]
#[path = "settings_vibe_limits.rs"]
pub mod settings_vibe_limits;

#[cfg(test)]
#[path = "sheet_a11y.rs"]
pub mod sheet_a11y;

