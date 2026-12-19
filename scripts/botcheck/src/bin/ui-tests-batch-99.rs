//! Rust ports for pending BotUI regressions (batch 99).
//!
//! Mapped JavaScript tests from `scripts/botcheck/pending.txt` lines 753-760:
//!   - botui/ui/suite/tests/webtest-docs-virtualize/30_remount_selection.js
//!   - botui/ui/suite/tests/webtest-docs-virtualize/31_edge_typing.js
//!   - botui/ui/suite/tests/webtest-drive-assistant-parity.js
//!   - botui/ui/suite/tests/webtest-gb7/00_harness.js
//!   - botui/ui/suite/tests/webtest-gb7/10_security.js
//!   - botui/ui/suite/tests/webtest-gb7/20_features.js
//!   - botui/ui/suite/tests/webtest-gb7/30_syntax.js
//!   - botui/ui/suite/tests/webtest-gb7/40_behaviour.js

#[cfg(test)]
#[path = "ui_tests_batch_99/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_99/docs_virtual_support.rs"]
mod docs_virtual_support;

#[cfg(test)]
#[path = "ui_tests_batch_99/docs_virtualize_remount.rs"]
mod docs_virtualize_remount;

#[cfg(test)]
#[path = "ui_tests_batch_99/docs_virtualize_edge_typing.rs"]
mod docs_virtualize_edge_typing;

#[cfg(test)]
#[path = "ui_tests_batch_99/drive_assistant_parity.rs"]
mod drive_assistant_parity;

#[cfg(test)]
#[path = "ui_tests_batch_99/gb7_harness.rs"]
mod gb7_harness;

#[cfg(test)]
#[path = "ui_tests_batch_99/gb7_security.rs"]
mod gb7_security;

#[cfg(test)]
#[path = "ui_tests_batch_99/gb7_features.rs"]
mod gb7_features;

#[cfg(test)]
#[path = "ui_tests_batch_99/gb7_syntax.rs"]
mod gb7_syntax;

#[cfg(test)]
#[path = "ui_tests_batch_99/gb7_behaviour.rs"]
mod gb7_behaviour;

#[cfg(test)]
#[path = "ui_tests_batch_99/gb7_deeplink.rs"]
mod gb7_deeplink;

fn main() {
    println!(
        "ui-tests-batch-99 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-99"
    );
}
