//! Converted feature test module (was `ui-tests-batch-69` / `src/bin/ui_tests_batch_69/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "plan_calendar.rs"]
pub mod plan_calendar;

#[cfg(test)]
#[path = "gantt_model.rs"]
pub mod gantt_model;

#[cfg(test)]
#[path = "new_task_model.rs"]
pub mod new_task_model;

#[cfg(test)]
#[path = "plan_empty_model.rs"]
pub mod plan_empty_model;

#[cfg(test)]
#[path = "plan_import_model.rs"]
pub mod plan_import_model;

#[cfg(test)]
#[path = "vision_selection.rs"]
pub mod vision_selection;

#[cfg(test)]
#[path = "vision_word_review.rs"]
pub mod vision_word_review;

#[cfg(test)]
#[path = "scan_job_model.rs"]
pub mod scan_job_model;

#[cfg(test)]
#[path = "scan_job_ui.rs"]
pub mod scan_job_ui;

#[cfg(test)]
#[path = "issue_3992.rs"]
pub mod issue_3992;

#[cfg(test)]
#[path = "issue_3993.rs"]
pub mod issue_3993;

#[cfg(test)]
#[path = "issue_3994.rs"]
pub mod issue_3994;

#[cfg(test)]
#[path = "issue_3995.rs"]
pub mod issue_3995;

#[cfg(test)]
#[path = "issue_3996.rs"]
pub mod issue_3996;

#[cfg(test)]
#[path = "issue_3999.rs"]
pub mod issue_3999;

#[cfg(test)]
#[path = "issue_4000.rs"]
pub mod issue_4000;

#[cfg(test)]
#[path = "issue_4001.rs"]
pub mod issue_4001;

#[cfg(test)]
#[path = "plan_sync_model.rs"]
pub mod plan_sync_model;

#[cfg(test)]
#[path = "plan_sync_client.rs"]
pub mod plan_sync_client;

#[cfg(test)]
#[path = "issue_4486.rs"]
pub mod issue_4486;
#[cfg(test)]
#[path = "issue_4487.rs"]
pub mod issue_4487;

