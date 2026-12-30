//! Converted feature test module (was `ui-tests-batch-41` / `src/bin/ui_tests_batch_41/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust ports of eight botui regression tests (batch 41):
//!   * issue_3722_active_content_policy_offline.js
//!   * issue_3723_offline_draft_retention_offline.js
//!   * docs_paste_caret_vm.js
//!   * docs_paste_offline.js
//!   * docs_typing_hot_path.js
//!   * project_xml_fidelity.js
//!   * issue_3728_explorer_startup.js
//!   * drive_root_my_files_race.js
//!
//! Each module reimplements the exercised policy/VM/model assertions and
//! fixtures in Rust using std, regex and serde_json, without spawning node or
//! python.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "campaigns_policy.rs"]
pub mod campaigns_policy;

#[cfg(test)]
#[path = "matrix_covers_every_feature_surface_pair_without.rs"]
pub mod matrix_covers_every_feature_surface_pair_without;

#[cfg(test)]
#[path = "draft_restore_model.rs"]
pub mod draft_restore_model;

#[cfg(test)]
#[path = "original_editor_recovers_draft_and_metadata_after.rs"]
pub mod original_editor_recovers_draft_and_metadata_after;

#[cfg(test)]
#[path = "docs_paste_offline.rs"]
pub mod docs_paste_offline;

#[cfg(test)]
#[path = "docs_paste_caret_vm.rs"]
pub mod docs_paste_caret_vm;

#[cfg(test)]
#[path = "docs_typing_hot_path.rs"]
pub mod docs_typing_hot_path;

#[cfg(test)]
#[path = "project_xml_fidelity.rs"]
pub mod project_xml_fidelity;

#[cfg(test)]
#[path = "project_loader.rs"]
pub mod project_loader;

#[cfg(test)]
#[path = "project_drive.rs"]
pub mod project_drive;

#[cfg(test)]
#[path = "classic_modules_load_as_one_ordered_wave_and_retry.rs"]
pub mod classic_modules_load_as_one_ordered_wave_and_retry;

#[cfg(test)]
#[path = "drive_root_my_files_race.rs"]
pub mod drive_root_my_files_race;

