//! Rust port of botcheck pending JS tests lines 161-168.
//!
//! Mapped JS files:
//!   * 3496_designer_align_test.js
//!   * 3603_notification_states_test.js
//!   * assistant-drive-stub-dom.js
//!   * chat-conv-stub-dom.js
//!   * chat-parity-stub-dom.js
//!   * fixtures/mpp/build_fixtures.js
//!   * gb_open_offline.js
//!   * issue_3327_offline.js

#[path = "ui_tests_batch_21/common.rs"]
mod common;
#[path = "ui_tests_batch_21/designer.rs"]
mod designer;
#[path = "ui_tests_batch_21/notifications.rs"]
mod notifications;
#[path = "ui_tests_batch_21/assistant_dom.rs"]
mod assistant_dom;
#[path = "ui_tests_batch_21/chat_conv_dom.rs"]
mod chat_conv_dom;
#[path = "ui_tests_batch_21/chat_parity_dom.rs"]
mod chat_parity_dom;
#[path = "ui_tests_batch_21/mpp_fixtures.rs"]
mod mpp_fixtures;
#[path = "ui_tests_batch_21/gb_open.rs"]
mod gb_open;
#[path = "ui_tests_batch_21/xrm_forms.rs"]
mod xrm_forms;

fn main() {
    println!("ui-tests-batch-21: run with `cargo test --bin ui-tests-batch-21`");
}
