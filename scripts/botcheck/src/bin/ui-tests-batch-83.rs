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
#[path = "ui_tests_batch_83/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_83/issue_3866.rs"]
mod issue_3866;

#[cfg(test)]
#[path = "ui_tests_batch_83/issue_3867.rs"]
mod issue_3867;

#[cfg(test)]
#[path = "ui_tests_batch_83/issue_3869.rs"]
mod issue_3869;

#[cfg(test)]
#[path = "ui_tests_batch_83/issue_3870.rs"]
mod issue_3870;

#[cfg(test)]
#[path = "ui_tests_batch_83/issue_3871.rs"]
mod issue_3871;

#[cfg(test)]
#[path = "ui_tests_batch_83/issue_3872.rs"]
mod issue_3872;

#[cfg(test)]
#[path = "ui_tests_batch_83/issue_3873.rs"]
mod issue_3873;

#[cfg(test)]
#[path = "ui_tests_batch_83/issue_3874.rs"]
mod issue_3874;

fn main() {
    println!(
        "ui-tests-batch-83 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-83"
    );
}
