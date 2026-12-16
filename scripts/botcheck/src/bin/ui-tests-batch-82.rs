//! Rust ports for pending BotUI regressions (batch 82).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/issue_4090_sla_boundaries_offline.js
//!   - botui/ui/suite/tests/issue_4093_analytics_periods_offline.js
//!   - botui/ui/suite/tests/issue_4095_integrations_job_selection_offline.js
//!   - botui/ui/suite/tests/issue_4097_editor_save_typing_offline.js

#[cfg(test)]
#[path = "ui_tests_batch_82/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_82/issue_4090.rs"]
mod issue_4090;

#[cfg(test)]
#[path = "ui_tests_batch_82/issue_4093.rs"]
mod issue_4093;

#[cfg(test)]
#[path = "ui_tests_batch_82/issue_4095.rs"]
mod issue_4095;

#[cfg(test)]
#[path = "ui_tests_batch_82/issue_4097.rs"]
mod issue_4097;

fn main() {
    println!(
        "ui-tests-batch-82 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-82"
    );
}
