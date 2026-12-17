//! Rust ports for pending BotUI regressions (batch 136).
//!
//! Mapped JavaScript tests (scripts/botcheck/pending.txt lines 1049-1056):
//!   - botui/ui/suite/tests/webtest-ui-bootbudget/10_measure.js
//!   - botui/ui/suite/tests/webtest-ui-bootbudget/20_criteria.js
//!   - botui/ui/suite/tests/webtest-ui-chat-mobile.js
//!   - botui/ui/suite/tests/webtest-ui-chat-mobile/00_harness.js
//!   - botui/ui/suite/tests/webtest-ui-chat-mobile/05_dom.js
//!   - botui/ui/suite/tests/webtest-ui-chat-mobile/10_virtualize.js
//!   - botui/ui/suite/tests/webtest-ui-chat-mobile/20_scroll.js
//!   - botui/ui/suite/tests/webtest-ui-chat-mobile/30_invariants.js
//!
//! The boot-budget tests are static HTML/source audits and are ported with a
//! pure-Rust tag scanner. The chat-mobile suite executes shipped modules in a
//! Node `vm` DOM stub; these ports use std/regex/serde_json only and never
//! spawn Node/Python or a JS VM. Runtime assertions are mirrored by pure-Rust
//! fixture models (chat_mobile_dom.rs, chat_mobile_harness.rs,
//! chat_mobile_runtime.rs) plus static source contracts; real vm/DOM and
//! browser keyboard/layout execution remain reported gaps.

#[cfg(test)]
#[path = "ui_tests_batch_136/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_136/bootbudget_measure.rs"]
mod bootbudget_measure;

#[cfg(test)]
#[path = "ui_tests_batch_136/bootbudget_criteria.rs"]
mod bootbudget_criteria;

#[cfg(test)]
#[path = "ui_tests_batch_136/chat_mobile_entry.rs"]
mod chat_mobile_entry;

#[cfg(test)]
#[path = "ui_tests_batch_136/chat_mobile_harness.rs"]
mod chat_mobile_harness;

#[cfg(test)]
#[path = "ui_tests_batch_136/chat_mobile_dom.rs"]
mod chat_mobile_dom;

#[cfg(test)]
#[path = "ui_tests_batch_136/chat_mobile_runtime.rs"]
mod chat_mobile_runtime;

#[cfg(test)]
#[path = "ui_tests_batch_136/chat_mobile_virtualize.rs"]
mod chat_mobile_virtualize;

#[cfg(test)]
#[path = "ui_tests_batch_136/chat_mobile_scroll.rs"]
mod chat_mobile_scroll;

#[cfg(test)]
#[path = "ui_tests_batch_136/chat_mobile_invariants.rs"]
mod chat_mobile_invariants;

fn main() {
    println!(
        "ui-tests-batch-136 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-136"
    );
}
