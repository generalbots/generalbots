//! Offline Rust ports of eight botui regression tests (batch 74):
//!   * issue_4075_player_speed_offline.js
//!   * issue_4076_calendar_availability_race.js
//!   * issue_4081_room_participants_offline.js
//!   * issue_4082_shared_team_email_offline.js
//!   * issue_4083_merge_preview_offline.js
//!   * issue_4084_handoff_transfer_drafts_offline.js
//!   * issue_4085_transfer_result_offline.js
//!   * issue_4087_tasks_recurrence_offline.js
//!
//! Each module reimplements the exercised VM/file assertions and fixtures in
//! Rust using std, regex and serde_json, without spawning node or python.

#[cfg(test)]
#[path = "ui_tests_batch_74/common.rs"]
mod common;

#[cfg(test)]
#[path = "ui_tests_batch_74/date_time.rs"]
mod date_time;

#[cfg(test)]
#[path = "ui_tests_batch_74/issue_4075.rs"]
mod issue_4075;

#[cfg(test)]
#[path = "ui_tests_batch_74/calendar_race.rs"]
mod calendar_race;

#[cfg(test)]
#[path = "ui_tests_batch_74/issue_4076.rs"]
mod issue_4076;

#[cfg(test)]
#[path = "ui_tests_batch_74/room_types.rs"]
mod room_types;

#[cfg(test)]
#[path = "ui_tests_batch_74/room_check.rs"]
mod room_check;

#[cfg(test)]
#[path = "ui_tests_batch_74/room_confirm.rs"]
mod room_confirm;

#[cfg(test)]
#[path = "ui_tests_batch_74/issue_4081.rs"]
mod issue_4081;

#[cfg(test)]
#[path = "ui_tests_batch_74/people_contacts.rs"]
mod people_contacts;

#[cfg(test)]
#[path = "ui_tests_batch_74/people_store.rs"]
mod people_store;

#[cfg(test)]
#[path = "ui_tests_batch_74/issue_4082.rs"]
mod issue_4082;

#[cfg(test)]
#[path = "ui_tests_batch_74/people_merge.rs"]
mod people_merge;

#[cfg(test)]
#[path = "ui_tests_batch_74/issue_4083.rs"]
mod issue_4083;

#[cfg(test)]
#[path = "ui_tests_batch_74/issue_4309.rs"]
mod issue_4309;

#[cfg(test)]
#[path = "ui_tests_batch_74/handoff.rs"]
mod handoff;

#[cfg(test)]
#[path = "ui_tests_batch_74/issue_4084.rs"]
mod issue_4084;

#[cfg(test)]
#[path = "ui_tests_batch_74/issue_4085.rs"]
mod issue_4085;

#[cfg(test)]
#[path = "ui_tests_batch_74/tasks_recurrence.rs"]
mod tasks_recurrence;

#[cfg(test)]
#[path = "ui_tests_batch_74/issue_4087.rs"]
mod issue_4087;

fn main() {
    println!(
        "ui-tests-batch-74 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-74"
    );
}
