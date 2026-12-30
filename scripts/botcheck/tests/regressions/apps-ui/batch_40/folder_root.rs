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
#[path = "docs_five_editors_conflict.rs"]
pub mod docs_five_editors_conflict;

#[cfg(test)]
#[path = "docs_js_number_model.rs"]
pub mod docs_js_number_model;

#[cfg(test)]
#[path = "docs_real_deck.rs"]
pub mod docs_real_deck;

#[cfg(test)]
#[path = "masters_model.rs"]
pub mod masters_model;

#[cfg(test)]
#[path = "masters_review.rs"]
pub mod masters_review;

#[cfg(test)]
#[path = "docs_comment_overlays.rs"]
pub mod docs_comment_overlays;

#[cfg(test)]
#[path = "classification.rs"]
pub mod classification;

#[cfg(test)]
#[path = "classification_policy_copies_and_labels.rs"]
pub mod classification_policy_copies_and_labels;

#[cfg(test)]
#[path = "level_policy.rs"]
pub mod level_policy;

#[cfg(test)]
#[path = "destination.rs"]
pub mod destination;

#[cfg(test)]
#[path = "docs_ai_allowed_destination_requires_consent_and.rs"]
pub mod docs_ai_allowed_destination_requires_consent_and;

#[cfg(test)]
#[path = "static.rs"]
pub mod static;

