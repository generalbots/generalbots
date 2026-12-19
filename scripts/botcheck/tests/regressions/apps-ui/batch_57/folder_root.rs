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
#[path = "issue_3838.rs"]
pub mod issue_3838;

#[cfg(test)]
#[path = "issue_3839.rs"]
pub mod issue_3839;

#[cfg(test)]
#[path = "issue_3840.rs"]
pub mod issue_3840;

#[cfg(test)]
#[path = "sheet_model.rs"]
pub mod sheet_model;

#[cfg(test)]
#[path = "sheet_context_fixture.rs"]
pub mod sheet_context_fixture;

#[cfg(test)]
#[path = "issue_3841_context.rs"]
pub mod issue_3841_context;

#[cfg(test)]
#[path = "issue_3841_stale.rs"]
pub mod issue_3841_stale;

#[cfg(test)]
#[path = "slides_model.rs"]
pub mod slides_model;

#[cfg(test)]
#[path = "issue_3842.rs"]
pub mod issue_3842;

#[cfg(test)]
#[path = "stream_model.rs"]
pub mod stream_model;

#[cfg(test)]
#[path = "issue_3843_dom.rs"]
pub mod issue_3843_dom;

#[cfg(test)]
#[path = "issue_3843_offline.rs"]
pub mod issue_3843_offline;

