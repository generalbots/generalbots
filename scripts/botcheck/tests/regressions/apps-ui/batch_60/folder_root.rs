//! Converted feature test module (was `ui-tests-batch-60` / `src/bin/ui_tests_batch_60/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust ports of eight botui regression tests (batch 60):
//!   * issue_3857_chat_edit_draft_offline.js
//!   * issue_3859_stream_copy_focus_offline.js
//!   * issue_3860_entity_chat_alt_c_offline.js
//!   * issue_3861_docs_ai_actions_offline.js
//!   * issue_3862_slides_ai_keyboard_offline.js
//!   * issue_3863_sheet_ai_dismiss_offline.js
//!   * issue_3864_mail_thread_target_offline.js
//!   * issue_3865_docs_enter_collab_offline.js
//!
//! Each module reimplements the exercised DOM/VM/file assertions and fixtures
//! in Rust using std, regex and serde_json, without spawning node or python.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "stream_model.rs"]
pub mod stream_model;

#[cfg(test)]
#[path = "docs_structure_dom.rs"]
pub mod docs_structure_dom;

#[cfg(test)]
#[path = "docs_structure_model.rs"]
pub mod docs_structure_model;

#[cfg(test)]
#[path = "chat_page_loads_the_editor_and_locale_strings_exist.rs"]
pub mod chat_page_loads_the_editor_and_locale_strings_exist;

#[cfg(test)]
#[path = "reconcile_and_action_sources_preserve_streaming.rs"]
pub mod reconcile_and_action_sources_preserve_streaming;

#[cfg(test)]
#[path = "entity_chat_alt_c_source_order.rs"]
pub mod entity_chat_alt_c_source_order;

#[cfg(test)]
#[path = "docs_ai_static_contract_keeps_actions_mounted_and.rs"]
pub mod docs_ai_static_contract_keeps_actions_mounted_and;

#[cfg(test)]
#[path = "slides_ai_fragment_keyboard_and_loader_contracts.rs"]
pub mod slides_ai_fragment_keyboard_and_loader_contracts;

#[cfg(test)]
#[path = "sheet_ai_static_contract_has_margins_loader_and.rs"]
pub mod sheet_ai_static_contract_has_margins_loader_and;

#[cfg(test)]
#[path = "mail_thread_selection_static_contract_and_locales.rs"]
pub mod mail_thread_selection_static_contract_and_locales;

#[cfg(test)]
#[path = "docs_enter_structure_source_contracts.rs"]
pub mod docs_enter_structure_source_contracts;

