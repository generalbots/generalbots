//! Converted feature test module (was `ui-tests-batch-56` / `src/bin/ui_tests_batch_56/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "mail_setup.rs"]
pub mod mail_setup;

#[cfg(test)]
#[path = "docs_improve.rs"]
pub mod docs_improve;

#[cfg(test)]
#[path = "slides_present_chat.rs"]
pub mod slides_present_chat;

#[cfg(test)]
#[path = "slides_notes_draft.rs"]
pub mod slides_notes_draft;

#[cfg(test)]
#[path = "slides_present_notes.rs"]
pub mod slides_present_notes;

#[cfg(test)]
#[path = "blockers_chat.rs"]
pub mod blockers_chat;

#[cfg(test)]
#[path = "mail_ask_chat.rs"]
pub mod mail_ask_chat;

#[cfg(test)]
#[path = "mail_reply_draft.rs"]
pub mod mail_reply_draft;

