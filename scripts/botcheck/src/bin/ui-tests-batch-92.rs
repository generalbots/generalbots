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
#[path = "ui_tests_batch_92/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_92/webtest_chat_vm_agent_parity.rs"]
mod webtest_chat_vm_agent_parity;

#[cfg(test)]
#[path = "ui_tests_batch_92/webtest_chat_ws_theme.rs"]
mod webtest_chat_ws_theme;

#[cfg(test)]
#[path = "ui_tests_batch_92/webtest_data_protection.rs"]
mod webtest_data_protection;

#[cfg(test)]
#[path = "ui_tests_batch_92/webtest_delta_records.rs"]
mod webtest_delta_records;

#[cfg(test)]
#[path = "ui_tests_batch_92/webtest_docs_eq.rs"]
mod webtest_docs_eq;

#[cfg(test)]
#[path = "ui_tests_batch_92/webtest_docs_eq_00_harness.rs"]
mod webtest_docs_eq_00_harness;

#[cfg(test)]
#[path = "ui_tests_batch_92/docs_eq_parser.rs"]
mod docs_eq_parser;

#[cfg(test)]
#[path = "ui_tests_batch_92/docs_eq_model.rs"]
mod docs_eq_model;

#[cfg(test)]
#[path = "ui_tests_batch_92/webtest_docs_eq_10_eq.rs"]
mod webtest_docs_eq_10_eq;

#[cfg(test)]
#[path = "ui_tests_batch_92/webtest_docs_find.rs"]
mod webtest_docs_find;

fn main() {
    println!(
        "ui-tests-batch-92 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-92"
    );
}
