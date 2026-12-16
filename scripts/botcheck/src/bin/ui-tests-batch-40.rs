//! Offline Rust ports of eight botui regression tests (batch 40):
//!   * issue_3710_docs_five_editors_offline.js
//!   * issue_3711_slides_thumb_window_offline.js
//!   * issue_3712_slides_ai_generated_content_offline.js
//!   * issue_3713_slides_masters_unified_offline.js
//!   * issue_3718_office_classification_test.js
//!   * issue_3719_collab_audience_offline.js
//!   * issue_3720_docs_ai_destination_offline.js
//!   * issue_3720_docs_ai_destination_static_offline.js
//!
//! Each module reimplements the exercised client policy/merge/DOM-state
//! assertions and source/wiring checks in Rust using std, regex and
//! serde_json, without spawning node or python.

#[cfg(test)]
#[path = "ui_tests_batch_40/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_40/conflict_merge.rs"]
mod conflict_merge;

#[cfg(test)]
#[path = "ui_tests_batch_40/conflict_guard.rs"]
mod conflict_guard;

#[cfg(test)]
#[path = "ui_tests_batch_40/issue_3710.rs"]
mod issue_3710;

#[cfg(test)]
#[path = "ui_tests_batch_40/issue_3711.rs"]
mod issue_3711;

#[cfg(test)]
#[path = "ui_tests_batch_40/issue_3712.rs"]
mod issue_3712;

#[cfg(test)]
#[path = "ui_tests_batch_40/masters_model.rs"]
mod masters_model;

#[cfg(test)]
#[path = "ui_tests_batch_40/masters_review.rs"]
mod masters_review;

#[cfg(test)]
#[path = "ui_tests_batch_40/issue_3713.rs"]
mod issue_3713;

#[cfg(test)]
#[path = "ui_tests_batch_40/classification.rs"]
mod classification;

#[cfg(test)]
#[path = "ui_tests_batch_40/issue_3718.rs"]
mod issue_3718;

#[cfg(test)]
#[path = "ui_tests_batch_40/issue_3719.rs"]
mod issue_3719;

#[cfg(test)]
#[path = "ui_tests_batch_40/destination.rs"]
mod destination;

#[cfg(test)]
#[path = "ui_tests_batch_40/issue_3720.rs"]
mod issue_3720;

#[cfg(test)]
#[path = "ui_tests_batch_40/issue_3720_static.rs"]
mod issue_3720_static;

fn main() {
    println!(
        "ui-tests-batch-40 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-40"
    );
}
