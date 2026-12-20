//! Converted feature test module (was `ui-tests-batch-94` / `src/bin/ui_tests_batch_94/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "docs_lang_data.rs"]
pub mod docs_lang_data;

#[cfg(test)]
#[path = "docs_lang_model.rs"]
pub mod docs_lang_model;

#[cfg(test)]
#[path = "docs_lang.rs"]
pub mod docs_lang;

#[cfg(test)]
#[path = "docs_large_fixture.rs"]
pub mod docs_large_fixture;

#[cfg(test)]
#[path = "docs_large_fixture_window.rs"]
pub mod docs_large_fixture_window;

