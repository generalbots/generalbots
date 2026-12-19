//! Converted feature test module (was `ui-tests-batch-58` / `src/bin/ui_tests_batch_58/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust ports of eight botui regression tests (batch 58):
//!   * issue_3844_sheet_ai_result_apply_offline.js
//!   * issue_3845_slides_ai_notes_offline.js
//!   * issue_3846_docs_ai_driver_offline.js
//!   * issue_3847_docs_ai_panel_prompt_offline.js
//!   * issue_3848_docs_ai_result_target_offline.js
//!   * issue_3849_stream_accumulation_offline.js
//!   * issue_3849_stream_whitespace_offline.js
//!   * issue_3850_docs_translate_apply_cancel_offline.js
//!
//! Each module reimplements the exercised DOM/VM/file assertions and fixtures
//! in Rust using std, regex and serde_json, without spawning node or python.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "sheet_ai_model.rs"]
pub mod sheet_ai_model;

#[cfg(test)]
#[path = "slides_ai_model.rs"]
pub mod slides_ai_model;

#[cfg(test)]
#[path = "stream_dom.rs"]
pub mod stream_dom;

#[cfg(test)]
#[path = "translate_model.rs"]
pub mod translate_model;

#[cfg(test)]
#[path = "issue_3844_sheet_ai.rs"]
pub mod issue_3844_sheet_ai;

#[cfg(test)]
#[path = "issue_3845_slides_ai.rs"]
pub mod issue_3845_slides_ai;

#[cfg(test)]
#[path = "issue_3846_docs_ai_driver.rs"]
pub mod issue_3846_docs_ai_driver;

#[cfg(test)]
#[path = "issue_3847_docs_ai_panel.rs"]
pub mod issue_3847_docs_ai_panel;

#[cfg(test)]
#[path = "issue_3848_docs_ai_result.rs"]
pub mod issue_3848_docs_ai_result;

#[cfg(test)]
#[path = "issue_3849_stream_accum.rs"]
pub mod issue_3849_stream_accum;

#[cfg(test)]
#[path = "issue_3849_stream_ws.rs"]
pub mod issue_3849_stream_ws;

#[cfg(test)]
#[path = "issue_3850_docs_translate.rs"]
pub mod issue_3850_docs_translate;

