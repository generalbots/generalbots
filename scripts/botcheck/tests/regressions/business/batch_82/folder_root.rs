//! Converted feature test module (was `ui-tests-batch-82` / `src/bin/ui_tests_batch_82/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports for pending BotUI regressions (batch 82).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/issue_4088_project_load_offline.js
//!   - botui/ui/suite/tests/issue_4090_sla_boundaries_offline.js
//!   - botui/ui/suite/tests/issue_4091_offline.js
//!   - botui/ui/suite/tests/issue_4093_analytics_periods_offline.js
//!   - botui/ui/suite/tests/issue_4095_integrations_job_selection_offline.js
//!   - botui/ui/suite/tests/issue_4096_review_cycle_offline.js
//!   - botui/ui/suite/tests/issue_4097_editor_save_typing_offline.js
//!   - botui/ui/suite/tests/issue_4098_instagram_metrics_offline.js

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "project_load_simulation_and_preview.rs"]
pub mod project_load_simulation_and_preview;

#[cfg(test)]
#[path = "sla_boundaries_keep_signed_duration_and_labels.rs"]
pub mod sla_boundaries_keep_signed_duration_and_labels;

#[cfg(test)]
#[path = "stock_readings_never_pass_when_unmeasured.rs"]
pub mod stock_readings_never_pass_when_unmeasured;

#[cfg(test)]
#[path = "analytics_period_events_are_scoped_and_localized.rs"]
pub mod analytics_period_events_are_scoped_and_localized;

#[cfg(test)]
#[path = "job_selection_ignores_stale_resume_and_audit.rs"]
pub mod job_selection_ignores_stale_resume_and_audit;

#[cfg(test)]
#[path = "review_cycle_uses_local_calendar_and_declared_fiscal.rs"]
pub mod review_cycle_uses_local_calendar_and_declared_fiscal;

#[cfg(test)]
#[path = "save_keeps_newer_typing_unsaved.rs"]
pub mod save_keeps_newer_typing_unsaved;

#[cfg(test)]
#[path = "instagram_metrics_are_measured_only.rs"]
pub mod instagram_metrics_are_measured_only;

#[cfg(test)]
#[path = "run_failure_reports_phase_and_keeps_retry_state.rs"]
pub mod run_failure_reports_phase_and_keeps_retry_state;

