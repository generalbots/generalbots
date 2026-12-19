//! Converted feature test module (was `ui-tests-batch-83` / `src/bin/ui_tests_batch_83/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports for pending BotUI regressions (batch 83).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/issue_3866_docs_startup_recovery_offline.js
//!   - botui/ui/suite/tests/issue_3867_docs_format_collab_offline.js
//!   - botui/ui/suite/tests/issue_3869_docs_insert_table_escape_offline.js
//!   - botui/ui/suite/tests/issue_3870_docs_insert_table_validation_offline.js
//!   - botui/ui/suite/tests/issue_3871_slides_masters_status_offline.js
//!   - botui/ui/suite/tests/issue_3872_slides_charts_grid_offline.js
//!   - botui/ui/suite/tests/issue_3873_slides_charts_focus_offline.js
//!   - botui/ui/suite/tests/issue_3874_slides_charts_columns_offline.js

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "issue_3866.rs"]
pub mod issue_3866;

#[cfg(test)]
#[path = "issue_3867.rs"]
pub mod issue_3867;

#[cfg(test)]
#[path = "issue_3869.rs"]
pub mod issue_3869;

#[cfg(test)]
#[path = "issue_3870.rs"]
pub mod issue_3870;

#[cfg(test)]
#[path = "issue_3871.rs"]
pub mod issue_3871;

#[cfg(test)]
#[path = "issue_3872.rs"]
pub mod issue_3872;

#[cfg(test)]
#[path = "issue_3873.rs"]
pub mod issue_3873;

#[cfg(test)]
#[path = "issue_3874.rs"]
pub mod issue_3874;

