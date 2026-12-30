//! Converted feature test module (was `ui-tests-batch-48` / `src/bin/ui_tests_batch_48/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust ports of eight botui regression tests (batch 48):
//!   * issue_3782_palette_keyboard_offline.js
//!   * issue_3783_palette_draft_offline.js
//!   * issue_3784_palette_at_commands_offline.js
//!   * issue_3785_palette_office_open_offline.js
//!   * issue_3786_project_task_fetch_offline.js
//!   * issue_3787_palette_editor_labels_offline.js
//!   * issue_3788_pivot_sheet_binding_offline.js
//!   * issue_3789_pivot_totals_offline.js
//!
//! Each module reimplements the exercised DOM/VM/file assertions and fixtures
//! in Rust using std, regex, serde_json and toml, without spawning node or
//! python.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "palette_score.rs"]
pub mod palette_score;

#[cfg(test)]
#[path = "palette_rank.rs"]
pub mod palette_rank;

#[cfg(test)]
#[path = "palette_render.rs"]
pub mod palette_render;

#[cfg(test)]
#[path = "palette_actions.rs"]
pub mod palette_actions;

#[cfg(test)]
#[path = "palette_fixtures.rs"]
pub mod palette_fixtures;

#[cfg(test)]
#[path = "palette_model.rs"]
pub mod palette_model;

#[cfg(test)]
#[path = "palette_keyboard_survives_rerenders_and_preserves.rs"]
pub mod palette_keyboard_survives_rerenders_and_preserves;

#[cfg(test)]
#[path = "existing_draft_opens_preview_and_keep_writing.rs"]
pub mod existing_draft_opens_preview_and_keep_writing;

#[cfg(test)]
#[path = "at_commands_parse_and_resolve_office_ids.rs"]
pub mod at_commands_parse_and_resolve_office_ids;

#[cfg(test)]
#[path = "navigation_rows_open_targets_without_touching_chat.rs"]
pub mod navigation_rows_open_targets_without_touching_chat;

#[cfg(test)]
#[path = "project_fixture.rs"]
pub mod project_fixture;

#[cfg(test)]
#[path = "empty_200_response_is_a_valid_first_use_plan.rs"]
pub mod empty_200_response_is_a_valid_first_use_plan;

#[cfg(test)]
#[path = "editor_fixture.rs"]
pub mod editor_fixture;

#[cfg(test)]
#[path = "baseline_and_six_issue_queries_prefer_editor_labels.rs"]
pub mod baseline_and_six_issue_queries_prefer_editor_labels;

#[cfg(test)]
#[path = "pivot_binding_fixture.rs"]
pub mod pivot_binding_fixture;

#[cfg(test)]
#[path = "pivot_opened_on_actual_reads_actual_not_plan.rs"]
pub mod pivot_opened_on_actual_reads_actual_not_plan;

#[cfg(test)]
#[path = "pivot_totals_fixture.rs"]
pub mod pivot_totals_fixture;

#[cfg(test)]
#[path = "seven_row_oracle_matches_every_metric.rs"]
pub mod seven_row_oracle_matches_every_metric;

