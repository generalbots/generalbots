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
#[path = "ui_tests_batch_58/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_58/sheet_ai_model.rs"]
mod sheet_ai_model;

#[cfg(test)]
#[path = "ui_tests_batch_58/slides_ai_model.rs"]
mod slides_ai_model;

#[cfg(test)]
#[path = "ui_tests_batch_58/stream_dom.rs"]
mod stream_dom;

#[cfg(test)]
#[path = "ui_tests_batch_58/translate_model.rs"]
mod translate_model;

#[cfg(test)]
#[path = "ui_tests_batch_58/issue_3844_sheet_ai.rs"]
mod issue_3844_sheet_ai;

#[cfg(test)]
#[path = "ui_tests_batch_58/issue_3845_slides_ai.rs"]
mod issue_3845_slides_ai;

#[cfg(test)]
#[path = "ui_tests_batch_58/issue_3846_docs_ai_driver.rs"]
mod issue_3846_docs_ai_driver;

#[cfg(test)]
#[path = "ui_tests_batch_58/issue_3847_docs_ai_panel.rs"]
mod issue_3847_docs_ai_panel;

#[cfg(test)]
#[path = "ui_tests_batch_58/issue_3848_docs_ai_result.rs"]
mod issue_3848_docs_ai_result;

#[cfg(test)]
#[path = "ui_tests_batch_58/issue_3849_stream_accum.rs"]
mod issue_3849_stream_accum;

#[cfg(test)]
#[path = "ui_tests_batch_58/issue_3849_stream_ws.rs"]
mod issue_3849_stream_ws;

#[cfg(test)]
#[path = "ui_tests_batch_58/issue_3850_docs_translate.rs"]
mod issue_3850_docs_translate;

fn main() {
    println!(
        "ui-tests-batch-58 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-58"
    );
}
