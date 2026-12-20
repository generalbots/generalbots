//! Converted feature test module (was `ui-tests-batch-76` / `src/bin/ui_tests_batch_76/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "issue_4099.rs"]
pub mod issue_4099;

#[cfg(test)]
#[path = "experiment.rs"]
pub mod experiment;

#[cfg(test)]
#[path = "issue_4100.rs"]
pub mod issue_4100;

#[cfg(test)]
#[path = "issue_4101.rs"]
pub mod issue_4101;

#[cfg(test)]
#[path = "issue_4102.rs"]
pub mod issue_4102;

#[cfg(test)]
#[path = "issue_4103.rs"]
pub mod issue_4103;

#[cfg(test)]
#[path = "retail_model.rs"]
pub mod retail_model;

#[cfg(test)]
#[path = "issue_4104.rs"]
pub mod issue_4104;

#[cfg(test)]
#[path = "analytics_model.rs"]
pub mod analytics_model;

#[cfg(test)]
#[path = "issue_4105.rs"]
pub mod issue_4105;

#[cfg(test)]
#[path = "issue_4107.rs"]
pub mod issue_4107;

