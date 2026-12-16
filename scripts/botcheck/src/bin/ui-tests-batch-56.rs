//! Offline Rust ports of eight botui regression tests (batch 56):
//!   * issue_3831_mail_onboarding_error_offline.js
//!   * issue_3832_docs_improve_offline.js
//!   * issue_3833_slides_present_chat_offline.js
//!   * issue_3834_chat_notes_draft_offline.js
//!   * issue_3834_slides_present_notes_offline.js
//!   * issue_3835_blockers_chat_offline.js
//!   * issue_3836_mail_ask_chat_offline.js
//!   * issue_3837_mail_reply_draft_offline.js
//!
//! Each module combines static guards over the shipped frontend sources and
//! locale catalogs with a compact Rust model of the exercised DOM/handoff
//! fixtures. No node or python process is spawned.

#[cfg(test)]
#[path = "ui_tests_batch_56/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_56/mail_setup.rs"]
mod mail_setup;

#[cfg(test)]
#[path = "ui_tests_batch_56/docs_improve.rs"]
mod docs_improve;

#[cfg(test)]
#[path = "ui_tests_batch_56/slides_present_chat.rs"]
mod slides_present_chat;

#[cfg(test)]
#[path = "ui_tests_batch_56/slides_notes_draft.rs"]
mod slides_notes_draft;

#[cfg(test)]
#[path = "ui_tests_batch_56/slides_present_notes.rs"]
mod slides_present_notes;

#[cfg(test)]
#[path = "ui_tests_batch_56/blockers_chat.rs"]
mod blockers_chat;

#[cfg(test)]
#[path = "ui_tests_batch_56/mail_ask_chat.rs"]
mod mail_ask_chat;

#[cfg(test)]
#[path = "ui_tests_batch_56/mail_reply_draft.rs"]
mod mail_reply_draft;

fn main() {
    println!(
        "ui-tests-batch-56 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-56"
    );
}
