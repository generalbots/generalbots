//! Offline Rust ports of eight botui regression tests (batch 44):
//!   * issue_3745_project_gantt_schedule_offline.js
//!   * issue_3746_mail_folder_delegation_offline.js
//!   * issue_3746_mail_search_offline.js
//!   * issue_3747_explorer_mobile_offline.js
//!   * issue_3748_office_mobile_editing_offline.js
//!   * issue_3749_project_mobile_geometry.js
//!   * issue_3749_project_mobile_offline.js
//!   * issue_3750_compact_forms_offline.js
//!
//! Each module reimplements the exercised DOM/VM/CSS/file assertions and
//! fixtures in Rust using std, regex, serde_json and toml, without spawning
//! node or python.

#[cfg(test)]
#[path = "ui_tests_batch_44/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_44/issue_3745_schedule.rs"]
mod issue_3745_schedule;

#[cfg(test)]
#[path = "ui_tests_batch_44/issue_3745_cpm.rs"]
mod issue_3745_cpm;

#[cfg(test)]
#[path = "ui_tests_batch_44/issue_3745.rs"]
mod issue_3745;

#[cfg(test)]
#[path = "ui_tests_batch_44/issue_3746_folder.rs"]
mod issue_3746_folder;

#[cfg(test)]
#[path = "ui_tests_batch_44/issue_3746_search_model.rs"]
mod issue_3746_search_model;

#[cfg(test)]
#[path = "ui_tests_batch_44/issue_3746_search.rs"]
mod issue_3746_search;

#[cfg(test)]
#[path = "ui_tests_batch_44/issue_3747.rs"]
mod issue_3747;

#[cfg(test)]
#[path = "ui_tests_batch_44/issue_3748.rs"]
mod issue_3748;

#[cfg(test)]
#[path = "ui_tests_batch_44/issue_3749_geometry.rs"]
mod issue_3749_geometry;

#[cfg(test)]
#[path = "ui_tests_batch_44/issue_3749_model.rs"]
mod issue_3749_model;

#[cfg(test)]
#[path = "ui_tests_batch_44/issue_3749_css.rs"]
mod issue_3749_css;

#[cfg(test)]
#[path = "ui_tests_batch_44/issue_3749_mobile.rs"]
mod issue_3749_mobile;

#[cfg(test)]
#[path = "ui_tests_batch_44/issue_3750.rs"]
mod issue_3750;

#[cfg(test)]
#[path = "ui_tests_batch_44/issue_3750_short.rs"]
mod issue_3750_short;

#[cfg(test)]
#[path = "ui_tests_batch_44/issue_3750_empty.rs"]
mod issue_3750_empty;

fn main() {
    println!(
        "ui-tests-batch-44 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-44"
    );
}
