//! Converted feature test module (was `ui-tests-batch-64` / `src/bin/ui_tests_batch_64/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust ports of eight botui regression tests (batch 64):
//!   * issue_3894_sheet_find_unicode_offsets_offline.js
//!   * issue_3895_slides_delivery_fields_offline.js
//!   * issue_3896_slides_analytics_dialogs_offline.js
//!   * issue_3897_docs_page_layout_offline.js
//!   * issue_3898_docs_page_margin_offline.js
//!   * issue_3900_sheet_undo_explicit_target_offline.js
//!   * issue_3901_sheet_replace_all_outcomes_offline.js
//!   * issue_3902_mail_rule_toggle_offline.js
//!
//! Each module reimplements the exercised DOM/VM/file assertions and fixtures
//! in Rust using std, regex and serde_json, without spawning node or python.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "sheet_find_model.rs"]
pub mod sheet_find_model;

#[cfg(test)]
#[path = "docs_page_model.rs"]
pub mod docs_page_model;

#[cfg(test)]
#[path = "docs_layout_model.rs"]
pub mod docs_layout_model;

#[cfg(test)]
#[path = "slides_delivery_model.rs"]
pub mod slides_delivery_model;

#[cfg(test)]
#[path = "slides_analytics_model.rs"]
pub mod slides_analytics_model;

#[cfg(test)]
#[path = "issue_3894.rs"]
pub mod issue_3894;

#[cfg(test)]
#[path = "issue_3895.rs"]
pub mod issue_3895;

#[cfg(test)]
#[path = "issue_3896.rs"]
pub mod issue_3896;

#[cfg(test)]
#[path = "issue_3897.rs"]
pub mod issue_3897;

#[cfg(test)]
#[path = "issue_3898.rs"]
pub mod issue_3898;

#[cfg(test)]
#[path = "issue_3900.rs"]
pub mod issue_3900;

#[cfg(test)]
#[path = "issue_3901.rs"]
pub mod issue_3901;

#[cfg(test)]
#[path = "issue_3902.rs"]
pub mod issue_3902;

