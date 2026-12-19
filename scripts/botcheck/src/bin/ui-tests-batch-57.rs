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
#[path = "ui_tests_batch_57/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_57/mail_model.rs"]
mod mail_model;

#[cfg(test)]
#[path = "ui_tests_batch_57/issue_3838.rs"]
mod issue_3838;

#[cfg(test)]
#[path = "ui_tests_batch_57/issue_3839.rs"]
mod issue_3839;

#[cfg(test)]
#[path = "ui_tests_batch_57/issue_3840.rs"]
mod issue_3840;

#[cfg(test)]
#[path = "ui_tests_batch_57/sheet_model.rs"]
mod sheet_model;

#[cfg(test)]
#[path = "ui_tests_batch_57/sheet_context_fixture.rs"]
mod sheet_context_fixture;

#[cfg(test)]
#[path = "ui_tests_batch_57/issue_3841_context.rs"]
mod issue_3841_context;

#[cfg(test)]
#[path = "ui_tests_batch_57/issue_3841_stale.rs"]
mod issue_3841_stale;

#[cfg(test)]
#[path = "ui_tests_batch_57/slides_model.rs"]
mod slides_model;

#[cfg(test)]
#[path = "ui_tests_batch_57/issue_3842.rs"]
mod issue_3842;

#[cfg(test)]
#[path = "ui_tests_batch_57/stream_model.rs"]
mod stream_model;

#[cfg(test)]
#[path = "ui_tests_batch_57/issue_3843_dom.rs"]
mod issue_3843_dom;

#[cfg(test)]
#[path = "ui_tests_batch_57/issue_3843_offline.rs"]
mod issue_3843_offline;

fn main() {
    println!(
        "ui-tests-batch-57 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-57"
    );
}
