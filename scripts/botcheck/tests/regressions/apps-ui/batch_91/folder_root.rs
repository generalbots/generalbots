//! Converted feature test module (was `ui-tests-batch-91` / `src/bin/ui_tests_batch_91/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "drive_upload.rs"]
pub mod drive_upload;

#[cfg(test)]
#[path = "oauth_acceptance.rs"]
pub mod oauth_acceptance;

#[cfg(test)]
#[path = "oauth_callback_errors.rs"]
pub mod oauth_callback_errors;

#[cfg(test)]
#[path = "oauth_resume_cleanup.rs"]
pub mod oauth_resume_cleanup;

#[cfg(test)]
#[path = "oauth_resume.rs"]
pub mod oauth_resume;

#[cfg(test)]
#[path = "oauth_success.rs"]
pub mod oauth_success;

#[cfg(test)]
#[path = "chat_parity_boot.rs"]
pub mod chat_parity_boot;

#[cfg(test)]
#[path = "chat_parity_gaps.rs"]
pub mod chat_parity_gaps;

