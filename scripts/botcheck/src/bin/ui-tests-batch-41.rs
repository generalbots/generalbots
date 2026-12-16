//! Offline Rust ports of eight botui regression tests (batch 41):
//!   * issue_3722_active_content_policy_offline.js
//!   * issue_3723_offline_draft_retention_offline.js
//!   * issue_3724_docs_paste_caret_vm.js
//!   * issue_3724_docs_paste_offline.js
//!   * issue_3725_docs_typing_hot_path.js
//!   * issue_3726_project_xml_fidelity.js
//!   * issue_3728_explorer_startup.js
//!   * issue_3729_drive_root_my_files_race.js
//!
//! Each module reimplements the exercised policy/VM/model assertions and
//! fixtures in Rust using std, regex and serde_json, without spawning node or
//! python.

#[cfg(test)]
#[path = "ui_tests_batch_41/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_41/issue_3722_policy.rs"]
mod issue_3722_policy;

#[cfg(test)]
#[path = "ui_tests_batch_41/issue_3722.rs"]
mod issue_3722;

#[cfg(test)]
#[path = "ui_tests_batch_41/issue_3723_model.rs"]
mod issue_3723_model;

#[cfg(test)]
#[path = "ui_tests_batch_41/issue_3723.rs"]
mod issue_3723;

#[cfg(test)]
#[path = "ui_tests_batch_41/issue_3724_docs_paste_offline.rs"]
mod issue_3724_docs_paste_offline;

#[cfg(test)]
#[path = "ui_tests_batch_41/issue_3724_docs_paste_caret_vm.rs"]
mod issue_3724_docs_paste_caret_vm;

#[cfg(test)]
#[path = "ui_tests_batch_41/issue_3725_docs_typing_hot_path.rs"]
mod issue_3725_docs_typing_hot_path;

#[cfg(test)]
#[path = "ui_tests_batch_41/issue_3726_project_xml_fidelity.rs"]
mod issue_3726_project_xml_fidelity;

#[cfg(test)]
#[path = "ui_tests_batch_41/issue_3728_loader.rs"]
mod issue_3728_loader;

#[cfg(test)]
#[path = "ui_tests_batch_41/issue_3728_drive.rs"]
mod issue_3728_drive;

#[cfg(test)]
#[path = "ui_tests_batch_41/issue_3728.rs"]
mod issue_3728;

#[cfg(test)]
#[path = "ui_tests_batch_41/issue_3729_drive_root_my_files_race.rs"]
mod issue_3729_drive_root_my_files_race;

fn main() {
    println!(
        "ui-tests-batch-41 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-41"
    );
}
