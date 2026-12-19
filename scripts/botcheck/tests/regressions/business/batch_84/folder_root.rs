//! Converted feature test module (was `ui-tests-batch-84` / `src/bin/ui_tests_batch_84/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "issue_4108.rs"]
pub mod issue_4108;

#[cfg(test)]
#[path = "issue_4109.rs"]
pub mod issue_4109;

#[cfg(test)]
#[path = "issue_4110.rs"]
pub mod issue_4110;

#[cfg(test)]
#[path = "issue_4111.rs"]
pub mod issue_4111;

#[cfg(test)]
#[path = "issue_4112.rs"]
pub mod issue_4112;

#[cfg(test)]
#[path = "issue_4114.rs"]
pub mod issue_4114;

#[cfg(test)]
#[path = "issue_4115.rs"]
pub mod issue_4115;

#[cfg(test)]
#[path = "issue_4116.rs"]
pub mod issue_4116;

