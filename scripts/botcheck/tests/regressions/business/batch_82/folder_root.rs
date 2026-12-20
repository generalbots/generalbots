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
#[path = "issue_4088.rs"]
pub mod issue_4088;

#[cfg(test)]
#[path = "issue_4090.rs"]
pub mod issue_4090;

#[cfg(test)]
#[path = "issue_4091.rs"]
pub mod issue_4091;

#[cfg(test)]
#[path = "issue_4093.rs"]
pub mod issue_4093;

#[cfg(test)]
#[path = "issue_4095.rs"]
pub mod issue_4095;

#[cfg(test)]
#[path = "issue_4096.rs"]
pub mod issue_4096;

#[cfg(test)]
#[path = "issue_4097.rs"]
pub mod issue_4097;

#[cfg(test)]
#[path = "issue_4098.rs"]
pub mod issue_4098;

#[cfg(test)]
#[path = "issue_4462.rs"]
pub mod issue_4462;

