//! Offline Rust ports of eight botui regression tests (batch 76).
//!
//! Mapped JavaScript tests:
//!   * botui/ui/suite/tests/issue_4099_frequency_preview_offline.js
//!   * botui/ui/suite/tests/issue_4100_ab_holdout_offline.js
//!   * botui/ui/suite/tests/issue_4101_review_plan_offline.js
//!   * botui/ui/suite/tests/issue_4102_handoff_reply_draft_offline.js
//!   * botui/ui/suite/tests/issue_4103_handoff_thread_offline.js
//!   * botui/ui/suite/tests/issue_4104_retail_replenishment_offline.js
//!   * botui/ui/suite/tests/issue_4105_comparable_periods_offline.js
//!   * botui/ui/suite/tests/issue_4107_hr_cycle_dates_offline.js
//!
//! Each module reproduces the exercised DOM/VM fixtures and file assertions in
//! Rust with std, regex and serde_json only.

#[cfg(test)]
#[path = "ui_tests_batch_76/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_76/issue_4099.rs"]
mod issue_4099;

#[cfg(test)]
#[path = "ui_tests_batch_76/experiment.rs"]
mod experiment;

#[cfg(test)]
#[path = "ui_tests_batch_76/issue_4100.rs"]
mod issue_4100;

#[cfg(test)]
#[path = "ui_tests_batch_76/issue_4101.rs"]
mod issue_4101;

#[cfg(test)]
#[path = "ui_tests_batch_76/issue_4102.rs"]
mod issue_4102;

#[cfg(test)]
#[path = "ui_tests_batch_76/issue_4103.rs"]
mod issue_4103;

#[cfg(test)]
#[path = "ui_tests_batch_76/retail_model.rs"]
mod retail_model;

#[cfg(test)]
#[path = "ui_tests_batch_76/issue_4104.rs"]
mod issue_4104;

#[cfg(test)]
#[path = "ui_tests_batch_76/analytics_model.rs"]
mod analytics_model;

#[cfg(test)]
#[path = "ui_tests_batch_76/issue_4105.rs"]
mod issue_4105;

#[cfg(test)]
#[path = "ui_tests_batch_76/issue_4107.rs"]
mod issue_4107;

fn main() {
    println!(
        "ui-tests-batch-76 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-76"
    );
}
