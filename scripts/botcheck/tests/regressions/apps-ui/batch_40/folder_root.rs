//! Converted feature test module (was `ui-tests-batch-40` / `src/bin/ui_tests_batch_40/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "conflict_merge.rs"]
pub mod conflict_merge;

#[cfg(test)]
#[path = "conflict_guard.rs"]
pub mod conflict_guard;

#[cfg(test)]
#[path = "issue_3710.rs"]
pub mod issue_3710;

#[cfg(test)]
#[path = "issue_3711.rs"]
pub mod issue_3711;

#[cfg(test)]
#[path = "issue_3712.rs"]
pub mod issue_3712;

#[cfg(test)]
#[path = "masters_model.rs"]
pub mod masters_model;

#[cfg(test)]
#[path = "masters_review.rs"]
pub mod masters_review;

#[cfg(test)]
#[path = "issue_3713.rs"]
pub mod issue_3713;

#[cfg(test)]
#[path = "classification.rs"]
pub mod classification;

#[cfg(test)]
#[path = "issue_3718.rs"]
pub mod issue_3718;

#[cfg(test)]
#[path = "issue_3719.rs"]
pub mod issue_3719;

#[cfg(test)]
#[path = "destination.rs"]
pub mod destination;

#[cfg(test)]
#[path = "issue_3720.rs"]
pub mod issue_3720;

#[cfg(test)]
#[path = "issue_3720_static.rs"]
pub mod issue_3720_static;

