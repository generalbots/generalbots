//! Converted feature test module (was `ui-tests-batch-92` / `src/bin/ui_tests_batch_92/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports for pending BotUI regressions (batch 92).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/webtest-chat-vm-agent-parity.js
//!   - botui/ui/suite/tests/webtest-chat-ws-theme.js
//!   - botui/ui/suite/tests/webtest-data-protection.js
//!   - botui/ui/suite/tests/webtest-delta-records.js
//!   - botui/ui/suite/tests/webtest-docs-eq.js
//!   - botui/ui/suite/tests/webtest-docs-eq/00_harness.js
//!   - botui/ui/suite/tests/webtest-docs-eq/10_eq.js
//!   - botui/ui/suite/tests/webtest-docs-find.js

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "webtest_chat_vm_agent_parity.rs"]
pub mod webtest_chat_vm_agent_parity;

#[cfg(test)]
#[path = "webtest_chat_ws_theme.rs"]
pub mod webtest_chat_ws_theme;

#[cfg(test)]
#[path = "webtest_data_protection.rs"]
pub mod webtest_data_protection;

#[cfg(test)]
#[path = "webtest_delta_records.rs"]
pub mod webtest_delta_records;

#[cfg(test)]
#[path = "docs_eq_parser.rs"]
pub mod docs_eq_parser;

#[cfg(test)]
#[path = "docs_eq_model.rs"]
pub mod docs_eq_model;

#[cfg(test)]
#[path = "webtest_docs_eq_10_eq.rs"]
pub mod webtest_docs_eq_10_eq;

