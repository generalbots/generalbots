//! Converted feature test module (was `ui-tests-batch-57` / `src/bin/ui_tests_batch_57/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust ports of eight botui regression tests (batch 57):
//!   * issue_3838_mail_smart_reply_selection_offline.js
//!   * issue_3839_mail_smart_reply_offline.js
//!   * issue_3840_slides_ai_prompt_offline.js
//!   * issue_3841_sheet_ai_context_offline.js
//!   * issue_3841_sheet_ai_stale_result_offline.js
//!   * issue_3842_slides_ai_request_offline.js
//!   * issue_3843_stream_selection_dom.js
//!   * issue_3843_stream_selection_offline.js
//!
//! Each module ports the shipped-source checks and minimal DOM/state fixtures
//! in Rust using std, regex and serde_json, without spawning node or python.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "mail_model.rs"]
pub mod mail_model;

#[cfg(test)]
#[path = "smart_reply_selection_sources_preserve_single.rs"]
pub mod smart_reply_selection_sources_preserve_single;

#[cfg(test)]
#[path = "smart_reply_sources_keep_grounding_contracts.rs"]
pub mod smart_reply_sources_keep_grounding_contracts;

#[cfg(test)]
#[path = "slides_ai_form_and_event_source_keep_live_prompt.rs"]
pub mod slides_ai_form_and_event_source_keep_live_prompt;

#[cfg(test)]
#[path = "sheet_model.rs"]
pub mod sheet_model;

#[cfg(test)]
#[path = "sheet_context_fixture.rs"]
pub mod sheet_context_fixture;

#[cfg(test)]
#[path = "sheet_context_contract.rs"]
pub mod sheet_context_contract;

#[cfg(test)]
#[path = "sheet_stale_contract.rs"]
pub mod sheet_stale_contract;

#[cfg(test)]
#[path = "slides_model.rs"]
pub mod slides_model;

#[cfg(test)]
#[path = "slides_request_sources_use_slide_index_and_locale.rs"]
pub mod slides_request_sources_use_slide_index_and_locale;

#[cfg(test)]
#[path = "stream_model.rs"]
pub mod stream_model;

#[cfg(test)]
#[path = "stream_selection_dom_fixture.rs"]
pub mod stream_selection_dom_fixture;

#[cfg(test)]
#[path = "streaming_reconciler_sources_keep_block_identity.rs"]
pub mod streaming_reconciler_sources_keep_block_identity;

