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
#[path = "store_task_search_static_catalogs_and_search_ranking.rs"]
pub mod store_task_search_static_catalogs_and_search_ranking;

#[cfg(test)]
#[path = "vision_history_payload_contract.rs"]
pub mod vision_history_payload_contract;

#[cfg(test)]
#[path = "alt_model.rs"]
pub mod alt_model;

#[cfg(test)]
#[path = "alt_text_review_flow_suggest_fail_compare_stale.rs"]
pub mod alt_text_review_flow_suggest_fail_compare_stale;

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
#[path = "carton_count_catalogs_model_and_panel.rs"]
pub mod carton_count_catalogs_model_and_panel;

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
#[path = "inspection_model_review_history_rotation_removal_and.rs"]
pub mod inspection_model_review_history_rotation_removal_and;
#[cfg(test)]
#[path = "database_csv_roundtrip_validation_and_job_guards.rs"]
pub mod database_csv_roundtrip_validation_and_job_guards;

#[cfg(test)]
#[path = "banking_statement_download_name_and_text_format.rs"]
pub mod banking_statement_download_name_and_text_format;

#[cfg(test)]
#[path = "minutes_header_markup_catalogs_css_and_label_widths.rs"]
pub mod minutes_header_markup_catalogs_css_and_label_widths;

