//! Converted feature test module (was `ui-tests-batch-41` / `src/bin/ui_tests_batch_41/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "issue_3722_policy.rs"]
pub mod issue_3722_policy;

#[cfg(test)]
#[path = "issue_3722.rs"]
pub mod issue_3722;

#[cfg(test)]
#[path = "issue_3723_model.rs"]
pub mod issue_3723_model;

#[cfg(test)]
#[path = "issue_3723.rs"]
pub mod issue_3723;

#[cfg(test)]
#[path = "issue_3724_docs_paste_offline.rs"]
pub mod issue_3724_docs_paste_offline;

#[cfg(test)]
#[path = "issue_3724_docs_paste_caret_vm.rs"]
pub mod issue_3724_docs_paste_caret_vm;

#[cfg(test)]
#[path = "issue_3725_docs_typing_hot_path.rs"]
pub mod issue_3725_docs_typing_hot_path;

#[cfg(test)]
#[path = "issue_3726_project_xml_fidelity.rs"]
pub mod issue_3726_project_xml_fidelity;

#[cfg(test)]
#[path = "issue_3728_loader.rs"]
pub mod issue_3728_loader;

#[cfg(test)]
#[path = "issue_3728_drive.rs"]
pub mod issue_3728_drive;

#[cfg(test)]
#[path = "issue_3728.rs"]
pub mod issue_3728;

#[cfg(test)]
#[path = "issue_3729_drive_root_my_files_race.rs"]
pub mod issue_3729_drive_root_my_files_race;

