//! Offline Rust ports of eight botui regression tests (batch 59):
//!   * issue_3851_sheet_chat_cell_save_offline.js
//!   * issue_3852_chat_emphasis_offline.js
//!   * issue_3853_chat_ptbr_action_list_offline.js
//!   * issue_3854_chat_hard_break_offline.js
//!   * issue_3855_docs_translate_collab_html_offline.js
//!   * issue_3855_docs_translate_collab_offline.js
//!   * issue_3856_next_milestone_offline.js
//!   * issue_3856_status_panel_targets_offline.js
//!
//! Each module ports the exercised source contracts and behavioural fixtures
//! in Rust using std, regex and serde_json, without spawning node or python.

#[cfg(test)]
#[path = "ui_tests_batch_59/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_59/chat_model.rs"]
mod chat_model;

#[cfg(test)]
#[path = "ui_tests_batch_59/docs_model.rs"]
mod docs_model;

#[cfg(test)]
#[path = "ui_tests_batch_59/sheet_model.rs"]
mod sheet_model;

#[cfg(test)]
#[path = "ui_tests_batch_59/css_model.rs"]
mod css_model;

#[cfg(test)]
#[path = "ui_tests_batch_59/issue_3851.rs"]
mod issue_3851;

#[cfg(test)]
#[path = "ui_tests_batch_59/issue_3852.rs"]
mod issue_3852;

#[cfg(test)]
#[path = "ui_tests_batch_59/issue_3853.rs"]
mod issue_3853;

#[cfg(test)]
#[path = "ui_tests_batch_59/issue_3854.rs"]
mod issue_3854;

#[cfg(test)]
#[path = "ui_tests_batch_59/issue_3855_collab.rs"]
mod issue_3855_collab;

#[cfg(test)]
#[path = "ui_tests_batch_59/issue_3855_html.rs"]
mod issue_3855_html;

#[cfg(test)]
#[path = "ui_tests_batch_59/issue_3856_milestone.rs"]
mod issue_3856_milestone;

#[cfg(test)]
#[path = "ui_tests_batch_59/issue_3856_targets.rs"]
mod issue_3856_targets;

fn main() {
    println!(
        "ui-tests-batch-59 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-59"
    );
}
