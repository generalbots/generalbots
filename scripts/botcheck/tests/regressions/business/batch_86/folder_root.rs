//! Converted feature test module (was `ui-tests-batch-86` / `src/bin/ui_tests_batch_86/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports for pending BotUI regressions (batch 86).
//!
//! Mapped JavaScript sources (pending lines 649-656):
//!   - botui/ui/suite/tests/issue_4158_sheet_export_menu_offline.js
//!   - botui/ui/suite/tests/issue_4159_offline.js
//!   - botui/ui/suite/tests/issue_kyc_stats_offline.js
//!   - botui/ui/suite/tests/issue_launcher_registry_fallback_offline.js
//!   - botui/ui/suite/tests/lib/fixture_contract_and_sheet_dialog_semantics.js
//!   - botui/ui/suite/tests/lib/sheet_task_fixture.js
//!   - botui/ui/suite/tests/lib/fixture_contract_and_preview_commit.js

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "sheet_export_menu_contract_and_placement.rs"]
pub mod sheet_export_menu_contract_and_placement;

#[cfg(test)]
#[path = "bus_catalog_semantics_and_exclusions.rs"]
pub mod bus_catalog_semantics_and_exclusions;

#[cfg(test)]
#[path = "kyc_stats.rs"]
pub mod kyc_stats;

#[cfg(test)]
#[path = "launcher_registry_fallback.rs"]
pub mod launcher_registry_fallback;

#[cfg(test)]
#[path = "fixture_contract_and_sheet_dialog_semantics.rs"]
pub mod fixture_contract_and_sheet_dialog_semantics;

#[cfg(test)]
#[path = "sheet_task_fixture.rs"]
pub mod sheet_task_fixture;

#[cfg(test)]
#[path = "fixture_contract_and_preview_commit.rs"]
pub mod fixture_contract_and_preview_commit;

#[cfg(test)]
#[path = "hr_review_fixture.rs"]
pub mod hr_review_fixture;

