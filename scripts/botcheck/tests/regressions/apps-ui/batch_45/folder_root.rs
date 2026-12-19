//! Converted feature test module (was `ui-tests-batch-45` / `src/bin/ui_tests_batch_45/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust ports of eight botui regression tests (batch 45):
//!   * issue_3754_sheet_blank_window_offline.js
//!   * issue_3754_sheet_list_fresh_offline.js
//!   * issue_3755_chat_reconnect_banner_offline.js
//!   * issue_3756_slides_open_from_files.js
//!   * issue_3757_mail_inbox_height_offline.js
//!   * issue_3758_xrm_new_menu_offline.js
//!   * issue_3759_explorer_sidebar_offline.js
//!   * issue_3760_drive_remount_offline.js
//!
//! Each module reimplements the exercised DOM/VM/file assertions and fixtures
//! in Rust using std, regex and serde_json, without spawning node or python.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "sheet_model.rs"]
pub mod sheet_model;

#[cfg(test)]
#[path = "issue_3754_sheet_blank.rs"]
pub mod issue_3754_sheet_blank;

#[cfg(test)]
#[path = "issue_3754_sheet_list.rs"]
pub mod issue_3754_sheet_list;

#[cfg(test)]
#[path = "issue_3755_chat.rs"]
pub mod issue_3755_chat;

#[cfg(test)]
#[path = "issue_3756_slides.rs"]
pub mod issue_3756_slides;

#[cfg(test)]
#[path = "issue_3757_mail.rs"]
pub mod issue_3757_mail;

#[cfg(test)]
#[path = "issue_3758_xrm.rs"]
pub mod issue_3758_xrm;

#[cfg(test)]
#[path = "issue_4308_xrm.rs"]
pub mod issue_4308_xrm;

#[cfg(test)]
#[path = "issue_3759_drive_sidebar.rs"]
pub mod issue_3759_drive_sidebar;

#[cfg(test)]
#[path = "issue_3760_drive_remount.rs"]
pub mod issue_3760_drive_remount;

