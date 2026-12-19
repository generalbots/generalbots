//! Converted feature test module (was `ui-tests-batch-71` / `src/bin/ui_tests_batch_71/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust ports of eight botui regression tests (batch 71):
//!   * issue_4023_pos_quantity_edit_offline.js
//!   * issue_4024_calculator_sign_offline.js
//!   * issue_4028_notepad_export_offline.js
//!   * issue_4030_notes_groups_offline.js
//!   * issue_4030_notes_groups_stub_dom.js
//!   * issue_4031_notes_reminders_offline.js
//!   * issue_4036_translation_stale_save_offline.js
//!   * issue_4038_timeclock_submit_offline.js
//!
//! Each module ports the exercised source contracts and behavioural fixtures
//! in Rust using std, regex and serde_json, without spawning node or python.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "notepad_export_types.rs"]
pub mod notepad_export_types;

#[cfg(test)]
#[path = "pos_quantity_model.rs"]
pub mod pos_quantity_model;

#[cfg(test)]
#[path = "timeclock_model.rs"]
pub mod timeclock_model;

#[cfg(test)]
#[path = "issue_4023.rs"]
pub mod issue_4023;

#[cfg(test)]
#[path = "pos_4325_model.rs"]
pub mod pos_4325_model;

#[cfg(test)]
#[path = "issue_4325.rs"]
pub mod issue_4325;

#[cfg(test)]
#[path = "issue_4024.rs"]
pub mod issue_4024;

#[cfg(test)]
#[path = "notepad_export_model.rs"]
pub mod notepad_export_model;

#[cfg(test)]
#[path = "issue_4028.rs"]
pub mod issue_4028;

#[cfg(test)]
#[path = "notes_groups_stub.rs"]
pub mod notes_groups_stub;

#[cfg(test)]
#[path = "issue_4030.rs"]
pub mod issue_4030;

#[cfg(test)]
#[path = "issue_4030_stub_dom.rs"]
pub mod issue_4030_stub_dom;

#[cfg(test)]
#[path = "notes_reminders_model.rs"]
pub mod notes_reminders_model;

#[cfg(test)]
#[path = "issue_4031.rs"]
pub mod issue_4031;

#[cfg(test)]
#[path = "issue_4036.rs"]
pub mod issue_4036;

#[cfg(test)]
#[path = "issue_4038.rs"]
pub mod issue_4038;

