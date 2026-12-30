//! Converted feature test module (was `ui-tests-batch-74` / `src/bin/ui_tests_batch_74/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "common.rs"]
pub mod common;

#[cfg(test)]
#[path = "date_time.rs"]
pub mod date_time;

#[cfg(test)]
#[path = "player_speed_retained_and_applied_to_late_media.rs"]
pub mod player_speed_retained_and_applied_to_late_media;

#[cfg(test)]
#[path = "calendar_race.rs"]
pub mod calendar_race;

#[cfg(test)]
#[path = "calendar_slot_race_and_draft_recheck.rs"]
pub mod calendar_slot_race_and_draft_recheck;

#[cfg(test)]
#[path = "room_types.rs"]
pub mod room_types;

#[cfg(test)]
#[path = "room_check.rs"]
pub mod room_check;

#[cfg(test)]
#[path = "room_confirm.rs"]
pub mod room_confirm;

#[cfg(test)]
#[path = "calendar_room_participants.rs"]
pub mod calendar_room_participants;

#[cfg(test)]
#[path = "people_contacts.rs"]
pub mod people_contacts;

#[cfg(test)]
#[path = "people_store.rs"]
pub mod people_store;

#[cfg(test)]
#[path = "people_shared_team_email.rs"]
pub mod people_shared_team_email;

#[cfg(test)]
#[path = "people_merge.rs"]
pub mod people_merge;

#[cfg(test)]
#[path = "people_merge_preview_reviewed_comparison.rs"]
pub mod people_merge_preview_reviewed_comparison;

#[cfg(test)]
#[path = "people_contact_email_entry.rs"]
pub mod people_contact_email_entry;

#[cfg(test)]
#[path = "handoff.rs"]
pub mod handoff;

#[cfg(test)]
#[path = "handoff_transfer_drafts_stay_per_conversation.rs"]
pub mod handoff_transfer_drafts_stay_per_conversation;

#[cfg(test)]
#[path = "handoff_late_transfer_result_belongs_to_submitter.rs"]
pub mod handoff_late_transfer_result_belongs_to_submitter;

#[cfg(test)]
#[path = "tasks_recurrence.rs"]
pub mod tasks_recurrence;

#[cfg(test)]
#[path = "tasks_recurrence_contract.rs"]
pub mod tasks_recurrence_contract;

