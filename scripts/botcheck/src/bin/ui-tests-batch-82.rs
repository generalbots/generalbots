//! Rust ports for pending BotUI regressions (batch 82).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/issue_4088_project_load_offline.js
//!   - botui/ui/suite/tests/issue_4090_sla_boundaries_offline.js
//!   - botui/ui/suite/tests/issue_4091_offline.js
//!   - botui/ui/suite/tests/issue_4093_analytics_periods_offline.js
//!   - botui/ui/suite/tests/issue_4095_integrations_job_selection_offline.js
//!   - botui/ui/suite/tests/issue_4096_review_cycle_offline.js
//!   - botui/ui/suite/tests/issue_4097_editor_save_typing_offline.js
//!   - botui/ui/suite/tests/issue_4098_instagram_metrics_offline.js

#[cfg(test)]
#[path = "ui_tests_batch_82/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_82/issue_4088.rs"]
mod issue_4088;

#[cfg(test)]
#[path = "ui_tests_batch_82/issue_4090.rs"]
mod issue_4090;

#[cfg(test)]
#[path = "ui_tests_batch_82/issue_4091.rs"]
mod issue_4091;

#[cfg(test)]
#[path = "ui_tests_batch_82/issue_4093.rs"]
mod issue_4093;

#[cfg(test)]
#[path = "ui_tests_batch_82/issue_4095.rs"]
mod issue_4095;

#[cfg(test)]
#[path = "ui_tests_batch_82/issue_4096.rs"]
mod issue_4096;

#[cfg(test)]
#[path = "ui_tests_batch_82/issue_4097.rs"]
mod issue_4097;

#[cfg(test)]
#[path = "ui_tests_batch_82/issue_4098.rs"]
mod issue_4098;

#[cfg(test)]
#[path = "ui_tests_batch_82/issue_4462.rs"]
mod issue_4462;

fn main() {
    println!(
        "ui-tests-batch-82 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-82"
    );
}
