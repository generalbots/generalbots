//! Converted feature test module (was `ui-tests-batch-62` / `src/bin/ui_tests_batch_62/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust ports of eight botui regression tests (batch 62):
//!   * issue_3875_project_fit_to_screen_offline.js
//!   * issue_3877_slides_format_toggle_offline.js
//!   * issue_3878_slides_undo_one_step_offline.js
//!   * issue_3879_sheet_goalseek_bracket_offline.js
//!   * issue_3880_slides_review_menu_offline.js
//!   * issue_3881_slides_insert_category_disarm_offline.js
//!   * issue_3882_slides_reuse_stale_offline.js
//!   * issue_3883_slides_bulk_labels_offline.js
//!
//! Each module ports the exercised source contracts and behavioural fixtures
//! in Rust using std, regex and serde_json, without spawning node or python.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "goal_seek_model.rs"]
pub mod goal_seek_model;

#[cfg(test)]
#[path = "insert_catalog.rs"]
pub mod insert_catalog;

#[cfg(test)]
#[path = "insert_model.rs"]
pub mod insert_model;

#[cfg(test)]
#[path = "review_model.rs"]
pub mod review_model;

#[cfg(test)]
#[path = "bulk_model.rs"]
pub mod bulk_model;

#[cfg(test)]
#[path = "project_fit_to_screen.rs"]
pub mod project_fit_to_screen;

#[cfg(test)]
#[path = "inline_style.rs"]
pub mod inline_style;

#[cfg(test)]
#[path = "slides_style_toggle_model.rs"]
pub mod slides_style_toggle_model;

#[cfg(test)]
#[path = "sheet_goalseek_bracket.rs"]
pub mod sheet_goalseek_bracket;

#[cfg(test)]
#[path = "slides_review_menu.rs"]
pub mod slides_review_menu;

#[cfg(test)]
#[path = "slides_insert_category_disarm.rs"]
pub mod slides_insert_category_disarm;

#[cfg(test)]
#[path = "slides_reuse_stale.rs"]
pub mod slides_reuse_stale;

#[cfg(test)]
#[path = "slides_bulk_labels.rs"]
pub mod slides_bulk_labels;

