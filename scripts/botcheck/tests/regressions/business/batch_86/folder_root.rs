//! Converted feature test module (was `ui-tests-batch-86` / `src/bin/ui_tests_batch_86/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports for pending BotUI regressions (batch 86).
//!
//! Mapped JavaScript sources (pending lines 649-656):
//!   - botui/ui/suite/tests/issue_4158_sheet_export_menu_offline.js
//!   - botui/ui/suite/tests/issue_4159_offline.js
//!   - botui/ui/suite/tests/issue_kyc_stats_offline.js
//!   - botui/ui/suite/tests/issue_launcher_registry_fallback_offline.js
//!   - botui/ui/suite/tests/lib/issue_3794_fixture.js
//!   - botui/ui/suite/tests/lib/issue_3799_sheet_task_fixture.js
//!   - botui/ui/suite/tests/lib/issue_3809_fixture.js
//!   - botui/ui/suite/tests/lib/issue_4109_hr_review_fixture.js

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "issue_4158.rs"]
pub mod issue_4158;

#[cfg(test)]
#[path = "issue_4159.rs"]
pub mod issue_4159;

#[cfg(test)]
#[path = "issue_kyc_stats.rs"]
pub mod issue_kyc_stats;

#[cfg(test)]
#[path = "issue_launcher_registry_fallback.rs"]
pub mod issue_launcher_registry_fallback;

#[cfg(test)]
#[path = "issue_3794_fixture.rs"]
pub mod issue_3794_fixture;

#[cfg(test)]
#[path = "issue_3799_sheet_task_fixture.rs"]
pub mod issue_3799_sheet_task_fixture;

#[cfg(test)]
#[path = "issue_3809_fixture.rs"]
pub mod issue_3809_fixture;

#[cfg(test)]
#[path = "issue_4109_hr_review_fixture.rs"]
pub mod issue_4109_hr_review_fixture;

