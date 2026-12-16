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
#[path = "ui_tests_batch_55/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_55/recipients_model.rs"]
mod recipients_model;

#[cfg(test)]
#[path = "ui_tests_batch_55/insert_world.rs"]
mod insert_world;

#[cfg(test)]
#[path = "ui_tests_batch_55/insert_dialog.rs"]
mod insert_dialog;

#[cfg(test)]
#[path = "ui_tests_batch_55/insert_hit.rs"]
mod insert_hit;

#[cfg(test)]
#[path = "ui_tests_batch_55/insert_url.rs"]
mod insert_url;

#[cfg(test)]
#[path = "ui_tests_batch_55/mail_draft_app.rs"]
mod mail_draft_app;

#[cfg(test)]
#[path = "ui_tests_batch_55/draft_restore_app.rs"]
mod draft_restore_app;

#[cfg(test)]
#[path = "ui_tests_batch_55/issue_3827_mail_forward_stub_dom.rs"]
mod issue_3827_mail_forward_stub_dom;

#[cfg(test)]
#[path = "ui_tests_batch_55/issue_3828_mail_autosave_address.rs"]
mod issue_3828_mail_autosave_address;

#[cfg(test)]
#[path = "ui_tests_batch_55/issue_3829_mail_draft_restore_confirm.rs"]
mod issue_3829_mail_draft_restore_confirm;

#[cfg(test)]
#[path = "ui_tests_batch_55/issue_3829_mail_draft_restore_layer.rs"]
mod issue_3829_mail_draft_restore_layer;

#[cfg(test)]
#[path = "ui_tests_batch_55/issue_3830_insert_world.rs"]
mod issue_3830_insert_world;

#[cfg(test)]
#[path = "ui_tests_batch_55/issue_3830_mail_insert_dialog.rs"]
mod issue_3830_mail_insert_dialog;

#[cfg(test)]
#[path = "ui_tests_batch_55/issue_3830_mail_insert_hit.rs"]
mod issue_3830_mail_insert_hit;

#[cfg(test)]
#[path = "ui_tests_batch_55/issue_3830_mail_insert_offline.rs"]
mod issue_3830_mail_insert_offline;

fn main() {
    println!(
        "ui-tests-batch-55 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-55"
    );
}
