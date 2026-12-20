//! Converted feature test module (was `ui-tests-batch-55` / `src/bin/ui_tests_batch_55/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust ports of eight botui regression tests (batch 55):
//!   * issue_3827_mail_forward_stub_dom.js
//!   * issue_3828_mail_autosave_address_offline.js
//!   * issue_3829_mail_draft_restore_confirm_offline.js
//!   * issue_3829_mail_draft_restore_layer_offline.js
//!   * issue_3830_insert_world.js
//!   * issue_3830_mail_insert_dialog_offline.js
//!   * issue_3830_mail_insert_hit_offline.js
//!   * issue_3830_mail_insert_offline.js
//!
//! Each module reimplements the exercised DOM/VM/locale/file assertions and
//! fixtures in Rust using std, regex and serde_json, without spawning node or
//! python.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "recipients_model.rs"]
pub mod recipients_model;

#[cfg(test)]
#[path = "insert_world.rs"]
pub mod insert_world;

#[cfg(test)]
#[path = "insert_dialog.rs"]
pub mod insert_dialog;

#[cfg(test)]
#[path = "insert_hit.rs"]
pub mod insert_hit;

#[cfg(test)]
#[path = "insert_url.rs"]
pub mod insert_url;

#[cfg(test)]
#[path = "mail_draft_app.rs"]
pub mod mail_draft_app;

#[cfg(test)]
#[path = "draft_restore_app.rs"]
pub mod draft_restore_app;

#[cfg(test)]
#[path = "issue_3827_mail_forward_stub_dom.rs"]
pub mod issue_3827_mail_forward_stub_dom;

#[cfg(test)]
#[path = "issue_3828_mail_autosave_address.rs"]
pub mod issue_3828_mail_autosave_address;

#[cfg(test)]
#[path = "issue_3829_mail_draft_restore_confirm.rs"]
pub mod issue_3829_mail_draft_restore_confirm;

#[cfg(test)]
#[path = "issue_3829_mail_draft_restore_layer.rs"]
pub mod issue_3829_mail_draft_restore_layer;

#[cfg(test)]
#[path = "issue_3830_insert_world.rs"]
pub mod issue_3830_insert_world;

#[cfg(test)]
#[path = "issue_3830_mail_insert_dialog.rs"]
pub mod issue_3830_mail_insert_dialog;

#[cfg(test)]
#[path = "issue_3830_mail_insert_hit.rs"]
pub mod issue_3830_mail_insert_hit;

#[cfg(test)]
#[path = "issue_3830_mail_insert_offline.rs"]
pub mod issue_3830_mail_insert_offline;

