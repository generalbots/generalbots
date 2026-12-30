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
#[path = "hr_timeline_is_shared_and_date_aware.rs"]
pub mod hr_timeline_is_shared_and_date_aware;

#[cfg(test)]
#[path = "hr_review_progress_workflow_contract.rs"]
pub mod hr_review_progress_workflow_contract;

#[cfg(test)]
#[path = "dependency_cycle_model_and_wiring.rs"]
pub mod dependency_cycle_model_and_wiring;

#[cfg(test)]
#[path = "capacity_preview_stays_offline_and_localized.rs"]
pub mod capacity_preview_stays_offline_and_localized;

#[cfg(test)]
#[path = "escalation_preview_reducer_and_contracts.rs"]
pub mod escalation_preview_reducer_and_contracts;

#[cfg(test)]
#[path = "relationship_history_engine_view_and_catalogs.rs"]
pub mod relationship_history_engine_view_and_catalogs;

#[cfg(test)]
#[path = "handoff_briefing_catchup_boundary_and_catalogs.rs"]
pub mod handoff_briefing_catchup_boundary_and_catalogs;

#[cfg(test)]
#[path = "resume_review_revisions_scope_and_catalogs.rs"]
pub mod resume_review_revisions_scope_and_catalogs;

