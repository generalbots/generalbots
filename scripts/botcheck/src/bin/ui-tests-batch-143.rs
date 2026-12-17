//! Rust port of the offline BotUI regression
//! `botui/ui/suite/goals/tests/issue_4220_4221_4222_offline.js`
//! (with the DOM/fetch harness `3373_3374_harness.js`).
//!
//! The JavaScript test loads the shipped Goals modules in a VM. Those modules
//! are not executed here; instead the pure review, briefing and follow-up
//! behaviour they exercise is mirrored with std/regex/serde_json fixture
//! models, and the server/UI source contracts are asserted directly.

#[cfg(test)]
#[path = "ui_tests_batch_143/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_143/review_state.rs"]
mod review_state;

#[cfg(test)]
#[path = "ui_tests_batch_143/review_load.rs"]
mod review_load;

#[cfg(test)]
#[path = "ui_tests_batch_143/issue_4220.rs"]
mod issue_4220;

#[cfg(test)]
#[path = "ui_tests_batch_143/issue_4221.rs"]
mod issue_4221;

#[cfg(test)]
#[path = "ui_tests_batch_143/issue_4222.rs"]
mod issue_4222;

#[cfg(test)]
#[path = "ui_tests_batch_143/contracts.rs"]
mod contracts;

fn main() {
    println!(
        "ui-tests-batch-143 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-143"
    );
}
