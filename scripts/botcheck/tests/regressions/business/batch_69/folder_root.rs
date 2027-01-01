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
#[path = "el_renders_zero_as_text_node_and_preserves_real.rs"]
pub mod el_renders_zero_as_text_node_and_preserves_real;

#[cfg(test)]
#[path = "new_task_draft_matches_offline.rs"]
pub mod new_task_draft_matches_offline;

#[cfg(test)]
#[path = "plan_calendar_day_offsets_match_offline.rs"]
pub mod plan_calendar_day_offsets_match_offline;

#[cfg(test)]
#[path = "plan_empty_state_matches_offline.rs"]
pub mod plan_empty_state_matches_offline;

#[cfg(test)]
#[path = "validation_units_name_reason_and_record.rs"]
pub mod validation_units_name_reason_and_record;

#[cfg(test)]
#[path = "normalised_space_clamping_and_whole_pixel_edges.rs"]
pub mod normalised_space_clamping_and_whole_pixel_edges;

#[cfg(test)]
#[path = "queue_normalization_threshold_and_service_words.rs"]
pub mod queue_normalization_threshold_and_service_words;

#[cfg(test)]
#[path = "partial_job_is_not_complete.rs"]
pub mod partial_job_is_not_complete;

#[cfg(test)]
#[path = "plan_sync_model.rs"]
pub mod plan_sync_model;

#[cfg(test)]
#[path = "plan_sync_client.rs"]
pub mod plan_sync_client;

#[cfg(test)]
#[path = "plan_task_contract_uses_progress_and_application.rs"]
pub mod plan_task_contract_uses_progress_and_application;
#[cfg(test)]
#[path = "plan_metadata_saves_bypass_move_preview_and_keep.rs"]
pub mod plan_metadata_saves_bypass_move_preview_and_keep;

