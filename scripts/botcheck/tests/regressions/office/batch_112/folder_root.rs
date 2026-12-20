//! Converted feature test module (was `ui-tests-batch-112` / `src/bin/ui_tests_batch_112/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports for pending BotUI regressions (batch 112).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/webtest-office-fidelity/88_calendar_events_normalize.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/89_cloud_shared_assets.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/90_session_gated_pollers.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/91_chrome_idle_task_budget.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/92_app_scoped_pollers.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/93_vm_tabs_poller_gate.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/94_auth_fetch_budget.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/95_open_close_null_classlist.js

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "calendar_events_normalize.rs"]
pub mod calendar_events_normalize;

#[cfg(test)]
#[path = "cloud_shared_assets.rs"]
pub mod cloud_shared_assets;

#[cfg(test)]
#[path = "session_gated_pollers.rs"]
pub mod session_gated_pollers;

#[cfg(test)]
#[path = "session_gated_interceptor.rs"]
pub mod session_gated_interceptor;

#[cfg(test)]
#[path = "chrome_idle_task_budget.rs"]
pub mod chrome_idle_task_budget;

#[cfg(test)]
#[path = "app_scoped_pollers.rs"]
pub mod app_scoped_pollers;

#[cfg(test)]
#[path = "vm_tabs_poller_gate.rs"]
pub mod vm_tabs_poller_gate;

#[cfg(test)]
#[path = "auth_fetch_budget.rs"]
pub mod auth_fetch_budget;

#[cfg(test)]
#[path = "open_close_null_classlist.rs"]
pub mod open_close_null_classlist;

