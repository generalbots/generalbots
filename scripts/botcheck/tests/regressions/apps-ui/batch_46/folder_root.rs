//! Converted feature test module (was `ui-tests-batch-46` / `src/bin/ui_tests_batch_46/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust ports of eight botui regression tests (batch 46):
//!   * botui/ui/suite/tests/issue_3763_mail_draft_truth_offline.js
//!   * botui/ui/suite/tests/issue_3764_sheet_late_open_offline.js
//!   * botui/ui/suite/tests/issue_3765_mail_load_more_fail_offline.js
//!   * botui/ui/suite/tests/issue_3766_drive_search_race_offline.js
//!   * botui/ui/suite/tests/issue_3767_sheet_sort_mixed_offline.js
//!   * botui/ui/suite/tests/issue_3768_project_list_busy_offline.js
//!   * botui/ui/suite/tests/issue_3769_docs_draft_title_offline.js
//!   * botui/ui/suite/tests/issue_3770_drive_upload_target_offline.js
//!
//! Each module pins the shipped source contract with regex/text checks and
//! reimplements the exercised DOM/VM/file assertions with minimal Rust models
//! using std, regex and serde_json. No node or python process is spawned.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "issue_3763.rs"]
pub mod issue_3763;

#[cfg(test)]
#[path = "issue_3764.rs"]
pub mod issue_3764;

#[cfg(test)]
#[path = "issue_3765_model.rs"]
pub mod issue_3765_model;

#[cfg(test)]
#[path = "issue_3765.rs"]
pub mod issue_3765;

#[cfg(test)]
#[path = "issue_3766_model.rs"]
pub mod issue_3766_model;

#[cfg(test)]
#[path = "issue_3766.rs"]
pub mod issue_3766;

#[cfg(test)]
#[path = "issue_3767.rs"]
pub mod issue_3767;

#[cfg(test)]
#[path = "issue_3768_model.rs"]
pub mod issue_3768_model;

#[cfg(test)]
#[path = "issue_3768.rs"]
pub mod issue_3768;

#[cfg(test)]
#[path = "issue_3769_model.rs"]
pub mod issue_3769_model;

#[cfg(test)]
#[path = "issue_3769_edit.rs"]
pub mod issue_3769_edit;

#[cfg(test)]
#[path = "issue_3769.rs"]
pub mod issue_3769;

#[cfg(test)]
#[path = "issue_3770.rs"]
pub mod issue_3770;

