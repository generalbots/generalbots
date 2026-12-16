//! Rust ports for pending BotUI regressions (batch 94).
//!
//! Mapped JavaScript tests from `scripts/botcheck/pending.txt` lines 713-720:
//!   - botui/ui/suite/tests/webtest-docs-lang.js
//!   - botui/ui/suite/tests/webtest-docs-lang/00_harness.js
//!   - botui/ui/suite/tests/webtest-docs-lang/10_lang.js
//!   - botui/ui/suite/tests/webtest-docs-large.js
//!   - botui/ui/suite/tests/webtest-docs-large/00_harness.js
//!   - botui/ui/suite/tests/webtest-docs-large/01_dom.js
//!   - botui/ui/suite/tests/webtest-docs-large/02_fixture.js
//!   - botui/ui/suite/tests/webtest-docs-large/10_fixture_window.js

#[cfg(test)]
#[path = "ui_tests_batch_94/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_94/docs_lang_entry.rs"]
mod docs_lang_entry;

#[cfg(test)]
#[path = "ui_tests_batch_94/docs_lang_harness.rs"]
mod docs_lang_harness;

#[cfg(test)]
#[path = "ui_tests_batch_94/docs_lang_data.rs"]
mod docs_lang_data;

#[cfg(test)]
#[path = "ui_tests_batch_94/docs_lang_model.rs"]
mod docs_lang_model;

#[cfg(test)]
#[path = "ui_tests_batch_94/docs_lang.rs"]
mod docs_lang;

#[cfg(test)]
#[path = "ui_tests_batch_94/docs_large_entry.rs"]
mod docs_large_entry;

#[cfg(test)]
#[path = "ui_tests_batch_94/docs_large_harness.rs"]
mod docs_large_harness;

#[cfg(test)]
#[path = "ui_tests_batch_94/docs_large_dom.rs"]
mod docs_large_dom;

#[cfg(test)]
#[path = "ui_tests_batch_94/docs_large_fixture.rs"]
mod docs_large_fixture;

#[cfg(test)]
#[path = "ui_tests_batch_94/docs_large_fixture_window.rs"]
mod docs_large_fixture_window;

fn main() {
    println!(
        "ui-tests-batch-94 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-94"
    );
}
