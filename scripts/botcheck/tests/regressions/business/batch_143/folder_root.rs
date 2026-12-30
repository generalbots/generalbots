//! Converted feature test module (was `ui-tests-batch-143` / `src/bin/ui_tests_batch_143/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust port of the offline BotUI regression
//! `botui/ui/suite/goals/tests/issue_4220_4221_4222_offline.js`
//! (with the DOM/fetch harness `3373_3374_harness.js`).
//!
//! The JavaScript test loads the shipped Goals modules in a VM. Those modules
//! are not executed here; instead the pure review, briefing and follow-up
//! behaviour they exercise is mirrored with std/regex/serde_json fixture
//! models, and the server/UI source contracts are asserted directly.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "review_state.rs"]
pub mod review_state;

#[cfg(test)]
#[path = "review_load.rs"]
pub mod review_load;

#[cfg(test)]
#[path = "partial_and_truncated_reviews_are_never_all_clear.rs"]
pub mod partial_and_truncated_reviews_are_never_all_clear;

#[cfg(test)]
#[path = "briefing_distinguishes_first_review_and_zero_change.rs"]
pub mod briefing_distinguishes_first_review_and_zero_change;

#[cfg(test)]
#[path = "preview_is_stable_and_requires_confirmation.rs"]
pub mod preview_is_stable_and_requires_confirmation;

#[cfg(test)]
#[path = "contracts.rs"]
pub mod contracts;

