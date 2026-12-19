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
#[path = "ui_tests_batch_72/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_72/meet_model.rs"]
mod meet_model;

#[cfg(test)]
#[path = "ui_tests_batch_72/goals_model.rs"]
mod goals_model;

#[cfg(test)]
#[path = "ui_tests_batch_72/minutes_model.rs"]
mod minutes_model;

#[cfg(test)]
#[path = "ui_tests_batch_72/issue_4039_timeclock.rs"]
mod issue_4039_timeclock;

#[cfg(test)]
#[path = "ui_tests_batch_72/issue_4044_meet_send.rs"]
mod issue_4044_meet_send;

#[cfg(test)]
#[path = "ui_tests_batch_72/issue_4045_meet_room_drafts.rs"]
mod issue_4045_meet_room_drafts;

#[cfg(test)]
#[path = "ui_tests_batch_72/issue_4047_research_share.rs"]
mod issue_4047_research_share;

#[cfg(test)]
#[path = "ui_tests_batch_72/issue_4049_goals_filters.rs"]
mod issue_4049_goals_filters;

#[cfg(test)]
#[path = "ui_tests_batch_72/issue_4049_goals_period.rs"]
mod issue_4049_goals_period;

#[cfg(test)]
#[path = "ui_tests_batch_72/issue_4050_minutes_followup.rs"]
mod issue_4050_minutes_followup;

#[cfg(test)]
#[path = "ui_tests_batch_72/issue_4053_clock.rs"]
mod issue_4053_clock;

fn main() {
    println!(
        "ui-tests-batch-72 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-72"
    );
}
