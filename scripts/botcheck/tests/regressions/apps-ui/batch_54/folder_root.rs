//! Converted feature test module (was `ui-tests-batch-54` / `src/bin/ui_tests_batch_54/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust ports of eight botui regression tests (batch 54):
//!   * issue_3821_mail_swipe_cancel_offline.js
//!   * issue_3822_slides_mobile_insert_fields_offline.js
//!   * issue_3822_slides_mobile_insert_offline.js
//!   * issue_3823_sheet_mobile_font_offline.js
//!   * issue_3824_docs_mobile_find_offline.js
//!   * issue_3825_sheet_command_entries_offline.js
//!   * issue_3826_mail_attachment_conversation_offline.js
//!   * issue_3827_mail_forward_body_offline.js
//!
//! Each module reimplements the exercised CSS/DOM/VM assertions and fixtures
//! in Rust with std, regex and serde_json; no node or python process is spawned.
//! Live browser geometry (docs find at 390x844/390x390/360x300 and sheet
//! overflow click-through at 320/390/760px) remains UAT-only and is reported
//! as a gap rather than approximated.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "swipe_model.rs"]
pub mod swipe_model;

#[cfg(test)]
#[path = "attachment_model.rs"]
pub mod attachment_model;

#[cfg(test)]
#[path = "forward_model.rs"]
pub mod forward_model;

#[cfg(test)]
#[path = "issue_3821.rs"]
pub mod issue_3821;

#[cfg(test)]
#[path = "issue_3822_fields.rs"]
pub mod issue_3822_fields;

#[cfg(test)]
#[path = "issue_3822_layout.rs"]
pub mod issue_3822_layout;

#[cfg(test)]
#[path = "issue_3823.rs"]
pub mod issue_3823;

#[cfg(test)]
#[path = "issue_3824.rs"]
pub mod issue_3824;

#[cfg(test)]
#[path = "issue_3825.rs"]
pub mod issue_3825;

#[cfg(test)]
#[path = "issue_3826.rs"]
pub mod issue_3826;

#[cfg(test)]
#[path = "issue_3827.rs"]
pub mod issue_3827;

