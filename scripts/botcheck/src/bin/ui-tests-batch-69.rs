//! Rust port of eight pending botui offline tests (batch 69):
//!   * issue_3992_plan_gantt_offline.js
//!   * issue_3993_plan_new_task_offline.js
//!   * issue_3994_plan_calendar_offline.js
//!   * issue_3995_plan_empty_offline.js
//!   * issue_3996_plan_import_offline.js
//!   * issue_3999_offline.js
//!   * issue_4000_ocr_word_review_offline.js
//!   * issue_4001_scan_job_reopen_offline.js
//!
//! Each module reproduces the exercised DOM/VM/file assertions with std,
//! regex and serde_json only; no node or python process is spawned.

#[cfg(test)]
#[path = "ui_tests_batch_69/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_69/plan_calendar.rs"]
mod plan_calendar;

#[cfg(test)]
#[path = "ui_tests_batch_69/gantt_model.rs"]
mod gantt_model;

#[cfg(test)]
#[path = "ui_tests_batch_69/new_task_model.rs"]
mod new_task_model;

#[cfg(test)]
#[path = "ui_tests_batch_69/plan_empty_model.rs"]
mod plan_empty_model;

#[cfg(test)]
#[path = "ui_tests_batch_69/plan_import_model.rs"]
mod plan_import_model;

#[cfg(test)]
#[path = "ui_tests_batch_69/vision_selection.rs"]
mod vision_selection;

#[cfg(test)]
#[path = "ui_tests_batch_69/vision_word_review.rs"]
mod vision_word_review;

#[cfg(test)]
#[path = "ui_tests_batch_69/scan_job_model.rs"]
mod scan_job_model;

#[cfg(test)]
#[path = "ui_tests_batch_69/scan_job_ui.rs"]
mod scan_job_ui;

#[cfg(test)]
#[path = "ui_tests_batch_69/issue_3992.rs"]
mod issue_3992;

#[cfg(test)]
#[path = "ui_tests_batch_69/issue_3993.rs"]
mod issue_3993;

#[cfg(test)]
#[path = "ui_tests_batch_69/issue_3994.rs"]
mod issue_3994;

#[cfg(test)]
#[path = "ui_tests_batch_69/issue_3995.rs"]
mod issue_3995;

#[cfg(test)]
#[path = "ui_tests_batch_69/issue_3996.rs"]
mod issue_3996;

#[cfg(test)]
#[path = "ui_tests_batch_69/issue_3999.rs"]
mod issue_3999;

#[cfg(test)]
#[path = "ui_tests_batch_69/issue_4000.rs"]
mod issue_4000;

#[cfg(test)]
#[path = "ui_tests_batch_69/issue_4001.rs"]
mod issue_4001;

#[cfg(test)]
#[path = "ui_tests_batch_69/plan_sync_model.rs"]
mod plan_sync_model;

#[cfg(test)]
#[path = "ui_tests_batch_69/plan_sync_client.rs"]
mod plan_sync_client;

#[cfg(test)]
#[path = "ui_tests_batch_69/issue_4486.rs"]
mod issue_4486;
#[cfg(test)]
#[path = "ui_tests_batch_69/issue_4487.rs"]
mod issue_4487;

fn main() {
    println!(
        "ui-tests-batch-69 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-69"
    );
}
