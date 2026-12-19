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
#[path = "ui_tests_batch_62/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_62/goal_seek_model.rs"]
mod goal_seek_model;

#[cfg(test)]
#[path = "ui_tests_batch_62/insert_catalog.rs"]
mod insert_catalog;

#[cfg(test)]
#[path = "ui_tests_batch_62/insert_model.rs"]
mod insert_model;

#[cfg(test)]
#[path = "ui_tests_batch_62/review_model.rs"]
mod review_model;

#[cfg(test)]
#[path = "ui_tests_batch_62/bulk_model.rs"]
mod bulk_model;

#[cfg(test)]
#[path = "ui_tests_batch_62/issue_3875.rs"]
mod issue_3875;

#[cfg(test)]
#[path = "ui_tests_batch_62/issue_3877.rs"]
mod issue_3877;

#[cfg(test)]
#[path = "ui_tests_batch_62/issue_3878.rs"]
mod issue_3878;

#[cfg(test)]
#[path = "ui_tests_batch_62/issue_3879.rs"]
mod issue_3879;

#[cfg(test)]
#[path = "ui_tests_batch_62/issue_3880.rs"]
mod issue_3880;

#[cfg(test)]
#[path = "ui_tests_batch_62/issue_3881.rs"]
mod issue_3881;

#[cfg(test)]
#[path = "ui_tests_batch_62/issue_3882.rs"]
mod issue_3882;

#[cfg(test)]
#[path = "ui_tests_batch_62/issue_3883.rs"]
mod issue_3883;

fn main() {
    println!(
        "ui-tests-batch-62 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-62"
    );
}
