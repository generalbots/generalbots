//! Rust ports for pending BotUI regressions (batch 84).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/issue_4108_hr_timeline_offline.js
//!   - botui/ui/suite/tests/issue_4109_hr_review_progress_offline.js
//!   - botui/ui/suite/tests/issue_4110_dependency_cycle_offline.js
//!   - botui/ui/suite/tests/issue_4111_tasks_capacity_offline.js
//!   - botui/ui/suite/tests/issue_4112_escalation_preview_offline.js
//!   - botui/ui/suite/tests/issue_4114_relationship_history_offline.js
//!   - botui/ui/suite/tests/issue_4115_handoff_briefing_catchup_offline.js
//!   - botui/ui/suite/tests/issue_4116_resume_review_offline.js

#[cfg(test)]
#[path = "ui_tests_batch_84/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_84/issue_4108.rs"]
mod issue_4108;

#[cfg(test)]
#[path = "ui_tests_batch_84/issue_4109.rs"]
mod issue_4109;

#[cfg(test)]
#[path = "ui_tests_batch_84/issue_4110.rs"]
mod issue_4110;

#[cfg(test)]
#[path = "ui_tests_batch_84/issue_4111.rs"]
mod issue_4111;

#[cfg(test)]
#[path = "ui_tests_batch_84/issue_4112.rs"]
mod issue_4112;

#[cfg(test)]
#[path = "ui_tests_batch_84/issue_4114.rs"]
mod issue_4114;

#[cfg(test)]
#[path = "ui_tests_batch_84/issue_4115.rs"]
mod issue_4115;

#[cfg(test)]
#[path = "ui_tests_batch_84/issue_4116.rs"]
mod issue_4116;

fn main() {
    println!(
        "ui-tests-batch-84 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-84"
    );
}
