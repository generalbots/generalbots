//! Converted feature test module (was `ui-tests-batch-72` / `src/bin/ui_tests_batch_72/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust ports of eight botui regression tests (batch 72):
//!   * issue_4039_timeclock_overtime_form_offline.js
//!   * issue_4044_meet_send_offline.js
//!   * issue_4045_meet_room_drafts_offline.js
//!   * issue_4047_research_share_clipboard_offline.js
//!   * issue_4049_goals_latest_filters_offline.js
//!   * issue_4049_goals_period_stale_offline.js
//!   * issue_4050_minutes_followup_draft_offline.js
//!   * issue_4053_clock_draft_refresh_offline.js
//!
//! Each module ports the shipped source assertions and state-machine fixtures
//! in Rust using std, regex and serde_json, without spawning node or python.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "meet_model.rs"]
pub mod meet_model;

#[cfg(test)]
#[path = "goals_model.rs"]
pub mod goals_model;

#[cfg(test)]
#[path = "minutes_model.rs"]
pub mod minutes_model;

#[cfg(test)]
#[path = "issue_4039_timeclock.rs"]
pub mod issue_4039_timeclock;

#[cfg(test)]
#[path = "issue_4044_meet_send.rs"]
pub mod issue_4044_meet_send;

#[cfg(test)]
#[path = "issue_4045_meet_room_drafts.rs"]
pub mod issue_4045_meet_room_drafts;

#[cfg(test)]
#[path = "issue_4047_research_share.rs"]
pub mod issue_4047_research_share;

#[cfg(test)]
#[path = "issue_4049_goals_filters.rs"]
pub mod issue_4049_goals_filters;

#[cfg(test)]
#[path = "issue_4049_goals_period.rs"]
pub mod issue_4049_goals_period;

#[cfg(test)]
#[path = "issue_4050_minutes_followup.rs"]
pub mod issue_4050_minutes_followup;

#[cfg(test)]
#[path = "issue_4053_clock.rs"]
pub mod issue_4053_clock;

