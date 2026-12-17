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
#[path = "ui_tests_batch_112/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_112/calendar_events_normalize.rs"]
mod calendar_events_normalize;

#[cfg(test)]
#[path = "ui_tests_batch_112/cloud_shared_assets.rs"]
mod cloud_shared_assets;

#[cfg(test)]
#[path = "ui_tests_batch_112/session_gated_pollers.rs"]
mod session_gated_pollers;

#[cfg(test)]
#[path = "ui_tests_batch_112/session_gated_interceptor.rs"]
mod session_gated_interceptor;

#[cfg(test)]
#[path = "ui_tests_batch_112/chrome_idle_task_budget.rs"]
mod chrome_idle_task_budget;

#[cfg(test)]
#[path = "ui_tests_batch_112/app_scoped_pollers.rs"]
mod app_scoped_pollers;

#[cfg(test)]
#[path = "ui_tests_batch_112/vm_tabs_poller_gate.rs"]
mod vm_tabs_poller_gate;

#[cfg(test)]
#[path = "ui_tests_batch_112/auth_fetch_budget.rs"]
mod auth_fetch_budget;

#[cfg(test)]
#[path = "ui_tests_batch_112/open_close_null_classlist.rs"]
mod open_close_null_classlist;

fn main() {
    println!(
        "ui-tests-batch-112 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-112"
    );
}
