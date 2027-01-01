//! Converted feature test module (was `ui-tests-batch-85` / `src/bin/ui_tests_batch_85/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "vibe_has_no_credential_resolver.rs"]
pub mod vibe_has_no_credential_resolver;

#[cfg(test)]
#[path = "settings_pending_footer_uses_live_catalog_counts.rs"]
pub mod settings_pending_footer_uses_live_catalog_counts;

#[cfg(test)]
#[path = "mobile_shell_navigation_reopens_and_closes_drawer.rs"]
pub mod mobile_shell_navigation_reopens_and_closes_drawer;

#[cfg(test)]
#[path = "mail_mobile_boot_waits_for_session_and_retries.rs"]
pub mod mail_mobile_boot_waits_for_session_and_retries;

#[cfg(test)]
#[path = "notification_contrast_and_sign_in_hint.rs"]
pub mod notification_contrast_and_sign_in_hint;

#[cfg(test)]
#[path = "launcher_search_indexes_docs_and_paper_aliases.rs"]
pub mod launcher_search_indexes_docs_and_paper_aliases;

#[cfg(test)]
#[path = "sheet_mobile_save_serializes_and_keeps_sheet_count.rs"]
pub mod sheet_mobile_save_serializes_and_keeps_sheet_count;

#[cfg(test)]
#[path = "docs_mobile_files_panel_scoped_and_never_blank.rs"]
pub mod docs_mobile_files_panel_scoped_and_never_blank;

