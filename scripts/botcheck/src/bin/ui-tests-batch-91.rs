//! Rust ports for pending BotUI regressions (batch 91).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/webtest-chat-drive-upload.js
//!   - botui/ui/suite/tests/webtest-chat-oauth-acceptance.js
//!   - botui/ui/suite/tests/webtest-chat-oauth-callback-errors.js
//!   - botui/ui/suite/tests/webtest-chat-oauth-resume-cleanup.js
//!   - botui/ui/suite/tests/webtest-chat-oauth-resume.js
//!   - botui/ui/suite/tests/webtest-chat-oauth-success.js
//!   - botui/ui/suite/tests/webtest-chat-parity-boot.js
//!   - botui/ui/suite/tests/webtest-chat-parity-gaps.js

#[cfg(test)]
#[path = "ui_tests_batch_91/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_91/drive_upload.rs"]
mod drive_upload;

#[cfg(test)]
#[path = "ui_tests_batch_91/oauth_acceptance.rs"]
mod oauth_acceptance;

#[cfg(test)]
#[path = "ui_tests_batch_91/oauth_callback_errors.rs"]
mod oauth_callback_errors;

#[cfg(test)]
#[path = "ui_tests_batch_91/oauth_resume_cleanup.rs"]
mod oauth_resume_cleanup;

#[cfg(test)]
#[path = "ui_tests_batch_91/oauth_resume.rs"]
mod oauth_resume;

#[cfg(test)]
#[path = "ui_tests_batch_91/oauth_success.rs"]
mod oauth_success;

#[cfg(test)]
#[path = "ui_tests_batch_91/chat_parity_boot.rs"]
mod chat_parity_boot;

#[cfg(test)]
#[path = "ui_tests_batch_91/chat_parity_gaps.rs"]
mod chat_parity_gaps;

fn main() {
    println!(
        "ui-tests-batch-91 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-91"
    );
}
