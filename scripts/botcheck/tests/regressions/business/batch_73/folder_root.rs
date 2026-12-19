//! Converted feature test module (was `ui-tests-batch-73` / `src/bin/ui_tests_batch_73/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust ports of eight botui regression tests (batch 73):
//!   * issue_4057_store_task_search_offline.js
//!   * issue_4058_vision_history_payload_offline.js
//!   * issue_4060_alt_text_offline.js
//!   * issue_4061_carton_count_offline.js
//!   * issue_4062_inspection_report_offline.js
//!   * issue_4065_database_csv_roundtrip_offline.js
//!   * issue_4070_banking_statement_format_offline.js
//!   * issue_4072_minutes_header_offline.js
//!
//! Each module reimplements the exercised model, DOM and file assertions in
//! Rust using std, regex and serde_json, without spawning node or python.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "store_model.rs"]
pub mod store_model;

#[cfg(test)]
#[path = "store_openability.rs"]
pub mod store_openability;

#[cfg(test)]
#[path = "store_fixture.rs"]
pub mod store_fixture;

#[cfg(test)]
#[path = "issue_4057.rs"]
pub mod issue_4057;

#[cfg(test)]
#[path = "issue_4058.rs"]
pub mod issue_4058;

#[cfg(test)]
#[path = "alt_model.rs"]
pub mod alt_model;

#[cfg(test)]
#[path = "issue_4060.rs"]
pub mod issue_4060;

#[cfg(test)]
#[path = "count_model.rs"]
pub mod count_model;

#[cfg(test)]
#[path = "count_review.rs"]
pub mod count_review;

#[cfg(test)]
#[path = "count_render.rs"]
pub mod count_render;

#[cfg(test)]
#[path = "issue_4061.rs"]
pub mod issue_4061;

#[cfg(test)]
#[path = "inspection_model.rs"]
pub mod inspection_model;

#[cfg(test)]
#[path = "inspection_storage.rs"]
pub mod inspection_storage;

#[cfg(test)]
#[path = "inspection_report.rs"]
pub mod inspection_report;

#[cfg(test)]
#[path = "inspection_panel.rs"]
pub mod inspection_panel;

#[cfg(test)]
#[path = "issue_4062.rs"]
pub mod issue_4062;
#[cfg(test)]
#[path = "issue_4065.rs"]
pub mod issue_4065;

#[cfg(test)]
#[path = "issue_4070.rs"]
pub mod issue_4070;

#[cfg(test)]
#[path = "issue_4072.rs"]
pub mod issue_4072;

