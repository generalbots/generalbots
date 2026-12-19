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
#[path = "ui_tests_batch_73/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_73/store_model.rs"]
mod store_model;

#[cfg(test)]
#[path = "ui_tests_batch_73/store_openability.rs"]
mod store_openability;

#[cfg(test)]
#[path = "ui_tests_batch_73/store_fixture.rs"]
mod store_fixture;

#[cfg(test)]
#[path = "ui_tests_batch_73/issue_4057.rs"]
mod issue_4057;

#[cfg(test)]
#[path = "ui_tests_batch_73/issue_4058.rs"]
mod issue_4058;

#[cfg(test)]
#[path = "ui_tests_batch_73/alt_model.rs"]
mod alt_model;

#[cfg(test)]
#[path = "ui_tests_batch_73/issue_4060.rs"]
mod issue_4060;

#[cfg(test)]
#[path = "ui_tests_batch_73/count_model.rs"]
mod count_model;

#[cfg(test)]
#[path = "ui_tests_batch_73/count_review.rs"]
mod count_review;

#[cfg(test)]
#[path = "ui_tests_batch_73/count_render.rs"]
mod count_render;

#[cfg(test)]
#[path = "ui_tests_batch_73/issue_4061.rs"]
mod issue_4061;

#[cfg(test)]
#[path = "ui_tests_batch_73/inspection_model.rs"]
mod inspection_model;

#[cfg(test)]
#[path = "ui_tests_batch_73/inspection_storage.rs"]
mod inspection_storage;

#[cfg(test)]
#[path = "ui_tests_batch_73/inspection_report.rs"]
mod inspection_report;

#[cfg(test)]
#[path = "ui_tests_batch_73/inspection_panel.rs"]
mod inspection_panel;

#[cfg(test)]
#[path = "ui_tests_batch_73/issue_4062.rs"]
mod issue_4062;
#[cfg(test)]
#[path = "ui_tests_batch_73/issue_4065.rs"]
mod issue_4065;

#[cfg(test)]
#[path = "ui_tests_batch_73/issue_4070.rs"]
mod issue_4070;

#[cfg(test)]
#[path = "ui_tests_batch_73/issue_4072.rs"]
mod issue_4072;


fn main() {
    println!(
        "ui-tests-batch-73 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-73"
    );
}
