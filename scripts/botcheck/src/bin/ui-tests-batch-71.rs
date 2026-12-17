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
#[path = "ui_tests_batch_71/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_71/notepad_export_types.rs"]
mod notepad_export_types;

#[cfg(test)]
#[path = "ui_tests_batch_71/pos_quantity_model.rs"]
mod pos_quantity_model;

#[cfg(test)]
#[path = "ui_tests_batch_71/timeclock_model.rs"]
mod timeclock_model;

#[cfg(test)]
#[path = "ui_tests_batch_71/issue_4023.rs"]
mod issue_4023;

#[cfg(test)]
#[path = "ui_tests_batch_71/pos_4325_model.rs"]
mod pos_4325_model;

#[cfg(test)]
#[path = "ui_tests_batch_71/issue_4325.rs"]
mod issue_4325;

#[cfg(test)]
#[path = "ui_tests_batch_71/issue_4024.rs"]
mod issue_4024;

#[cfg(test)]
#[path = "ui_tests_batch_71/notepad_export_model.rs"]
mod notepad_export_model;

#[cfg(test)]
#[path = "ui_tests_batch_71/issue_4028.rs"]
mod issue_4028;

#[cfg(test)]
#[path = "ui_tests_batch_71/notes_groups_stub.rs"]
mod notes_groups_stub;

#[cfg(test)]
#[path = "ui_tests_batch_71/issue_4030.rs"]
mod issue_4030;

#[cfg(test)]
#[path = "ui_tests_batch_71/issue_4030_stub_dom.rs"]
mod issue_4030_stub_dom;

#[cfg(test)]
#[path = "ui_tests_batch_71/notes_reminders_model.rs"]
mod notes_reminders_model;

#[cfg(test)]
#[path = "ui_tests_batch_71/issue_4031.rs"]
mod issue_4031;

#[cfg(test)]
#[path = "ui_tests_batch_71/issue_4036.rs"]
mod issue_4036;

#[cfg(test)]
#[path = "ui_tests_batch_71/issue_4038.rs"]
mod issue_4038;

fn main() {
    println!(
        "ui-tests-batch-71 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-71"
    );
}
