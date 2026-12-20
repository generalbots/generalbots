//! Converted feature test module (was `ui-tests-batch-21` / `src/bin/ui_tests_batch_21/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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

#[path = "common.rs"]
pub mod common;
#[path = "designer.rs"]
pub mod designer;
#[path = "notifications.rs"]
pub mod notifications;
#[path = "assistant_dom.rs"]
pub mod assistant_dom;
#[path = "chat_conv_dom.rs"]
pub mod chat_conv_dom;
#[path = "chat_parity_dom.rs"]
pub mod chat_parity_dom;
#[path = "mpp_fixtures.rs"]
pub mod mpp_fixtures;
#[path = "gb_open.rs"]
pub mod gb_open;
#[path = "xrm_forms.rs"]
pub mod xrm_forms;

