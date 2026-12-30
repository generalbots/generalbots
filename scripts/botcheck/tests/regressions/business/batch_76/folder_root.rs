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
#[path = "frequency_preview_model.rs"]
pub mod frequency_preview_model;

#[cfg(test)]
#[path = "experiment.rs"]
pub mod experiment;

#[cfg(test)]
#[path = "fixture_splits_1000_into_450_450.rs"]
pub mod fixture_splits_1000_into_450_450;

#[cfg(test)]
#[path = "review_planner_calendar_model.rs"]
pub mod review_planner_calendar_model;

#[cfg(test)]
#[path = "drafts_follow_their_conversation.rs"]
pub mod drafts_follow_their_conversation;

#[cfg(test)]
#[path = "delayed_thread_response_never_paints_another.rs"]
pub mod delayed_thread_response_never_paints_another;

#[cfg(test)]
#[path = "retail_model.rs"]
pub mod retail_model;

#[cfg(test)]
#[path = "fixture_arithmetic_target_usable_shortfall_proposal.rs"]
pub mod fixture_arithmetic_target_usable_shortfall_proposal;

#[cfg(test)]
#[path = "analytics_model.rs"]
pub mod analytics_model;

#[cfg(test)]
#[path = "comparable_cohort_uses_same_local_slot_and_median.rs"]
pub mod comparable_cohort_uses_same_local_slot_and_median;

#[cfg(test)]
#[path = "starting_a_quarterly_review_sends_reviewed_date.rs"]
pub mod starting_a_quarterly_review_sends_reviewed_date;

