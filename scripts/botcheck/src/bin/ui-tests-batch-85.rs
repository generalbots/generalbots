//! Rust ports for pending BotUI regressions (batch 85).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/issue_4150_vibe_credentials_offline.js
//!   - botui/ui/suite/tests/issue_4151_settings_pending_i18n_offline.js
//!   - botui/ui/suite/tests/issue_4152_mobile_shell_navigation_offline.js
//!   - botui/ui/suite/tests/issue_4153_mail_mobile_loading_offline.js
//!   - botui/ui/suite/tests/issue_4154_notification_contrast_offline.js
//!   - botui/ui/suite/tests/issue_4155_launcher_docs_search_offline.js
//!   - botui/ui/suite/tests/issue_4156_sheet_mobile_save_reopen_offline.js
//!   - botui/ui/suite/tests/issue_4157_docs_mobile_files_offline.js

#[cfg(test)]
#[path = "ui_tests_batch_85/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_85/issue_4150.rs"]
mod issue_4150;

#[cfg(test)]
#[path = "ui_tests_batch_85/issue_4151.rs"]
mod issue_4151;

#[cfg(test)]
#[path = "ui_tests_batch_85/issue_4152.rs"]
mod issue_4152;

#[cfg(test)]
#[path = "ui_tests_batch_85/issue_4153.rs"]
mod issue_4153;

#[cfg(test)]
#[path = "ui_tests_batch_85/issue_4154.rs"]
mod issue_4154;

#[cfg(test)]
#[path = "ui_tests_batch_85/issue_4155.rs"]
mod issue_4155;

#[cfg(test)]
#[path = "ui_tests_batch_85/issue_4156.rs"]
mod issue_4156;

#[cfg(test)]
#[path = "ui_tests_batch_85/issue_4157.rs"]
mod issue_4157;

fn main() {
    println!(
        "ui-tests-batch-85 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-85"
    );
}
