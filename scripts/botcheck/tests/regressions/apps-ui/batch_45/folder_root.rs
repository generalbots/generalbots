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
#[path = "sheet_blank.rs"]
pub mod sheet_blank;

#[cfg(test)]
#[path = "sheet_list.rs"]
pub mod sheet_list;

#[cfg(test)]
#[path = "chat_reconnect_banner_is_scoped_and_not_a_desktop.rs"]
pub mod chat_reconnect_banner_is_scoped_and_not_a_desktop;

#[cfg(test)]
#[path = "slides_surface.rs"]
pub mod slides_surface;

#[cfg(test)]
#[path = "mail_surface.rs"]
pub mod mail_surface;

#[cfg(test)]
#[path = "xrm_new_menu_css_html_and_focus_contract.rs"]
pub mod xrm_new_menu_css_html_and_focus_contract;

#[cfg(test)]
#[path = "xrm_4308_rejected_record_save_shows_error_and_keeps.rs"]
pub mod xrm_4308_rejected_record_save_shows_error_and_keeps;

#[cfg(test)]
#[path = "drive_sidebar.rs"]
pub mod drive_sidebar;

#[cfg(test)]
#[path = "drive_remount.rs"]
pub mod drive_remount;

