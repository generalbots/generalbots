//! Converted feature test module (was `ui-tests-batch-44` / `src/bin/ui_tests_batch_44/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "issue_3745_schedule.rs"]
pub mod issue_3745_schedule;

#[cfg(test)]
#[path = "issue_3745_cpm.rs"]
pub mod issue_3745_cpm;

#[cfg(test)]
#[path = "issue_3745.rs"]
pub mod issue_3745;

#[cfg(test)]
#[path = "issue_3746_folder.rs"]
pub mod issue_3746_folder;

#[cfg(test)]
#[path = "issue_3746_search_model.rs"]
pub mod issue_3746_search_model;

#[cfg(test)]
#[path = "issue_3746_search.rs"]
pub mod issue_3746_search;

#[cfg(test)]
#[path = "issue_3747.rs"]
pub mod issue_3747;

#[cfg(test)]
#[path = "issue_3748.rs"]
pub mod issue_3748;

#[cfg(test)]
#[path = "issue_3749_geometry.rs"]
pub mod issue_3749_geometry;

#[cfg(test)]
#[path = "issue_3749_model.rs"]
pub mod issue_3749_model;

#[cfg(test)]
#[path = "issue_3749_css.rs"]
pub mod issue_3749_css;

#[cfg(test)]
#[path = "issue_3749_mobile.rs"]
pub mod issue_3749_mobile;

#[cfg(test)]
#[path = "issue_3750.rs"]
pub mod issue_3750;

#[cfg(test)]
#[path = "issue_3750_short.rs"]
pub mod issue_3750_short;

#[cfg(test)]
#[path = "issue_3750_empty.rs"]
pub mod issue_3750_empty;

