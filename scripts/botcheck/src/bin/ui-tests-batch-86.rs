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
#[path = "ui_tests_batch_86/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_86/issue_4158.rs"]
mod issue_4158;

#[cfg(test)]
#[path = "ui_tests_batch_86/issue_4159.rs"]
mod issue_4159;

#[cfg(test)]
#[path = "ui_tests_batch_86/issue_kyc_stats.rs"]
mod issue_kyc_stats;

#[cfg(test)]
#[path = "ui_tests_batch_86/issue_launcher_registry_fallback.rs"]
mod issue_launcher_registry_fallback;

#[cfg(test)]
#[path = "ui_tests_batch_86/issue_3794_fixture.rs"]
mod issue_3794_fixture;

#[cfg(test)]
#[path = "ui_tests_batch_86/issue_3799_sheet_task_fixture.rs"]
mod issue_3799_sheet_task_fixture;

#[cfg(test)]
#[path = "ui_tests_batch_86/issue_3809_fixture.rs"]
mod issue_3809_fixture;

#[cfg(test)]
#[path = "ui_tests_batch_86/issue_4109_hr_review_fixture.rs"]
mod issue_4109_hr_review_fixture;

fn main() {
    println!(
        "ui-tests-batch-86 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-86"
    );
}
