//! Converted feature test module (was `ui-tests-batch-114` / `src/bin/ui_tests_batch_114/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports for pending BotUI regressions (batch 114).
//!
//! Mapped JavaScript tests (scripts/botcheck/pending.txt lines 873-880):
//!   - botui/ui/suite/tests/webtest-office-large/11_sheet.js
//!   - botui/ui/suite/tests/webtest-office-large/12_slides.js
//!   - botui/ui/suite/tests/webtest-office-large/20_vm.js
//!   - botui/ui/suite/tests/webtest-office-large/30_complete.js
//!   - botui/ui/suite/tests/webtest-office-search.js
//!   - botui/ui/suite/tests/webtest-office-search/00_harness.js
//!   - botui/ui/suite/tests/webtest-office-search/01_dom.js
//!   - botui/ui/suite/tests/webtest-office-search/02_sandbox.js

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "office_large_sheet.rs"]
pub mod office_large_sheet;

#[cfg(test)]
#[path = "office_large_slides.rs"]
pub mod office_large_slides;

#[cfg(test)]
#[path = "office_large_docs_vm.rs"]
pub mod office_large_docs_vm;

#[cfg(test)]
#[path = "office_large_matrix.rs"]
pub mod office_large_matrix;

#[cfg(test)]
#[path = "office_search_runner.rs"]
pub mod office_search_runner;

#[cfg(test)]
#[path = "office_search_harness.rs"]
pub mod office_search_harness;

#[cfg(test)]
#[path = "office_search_dom.rs"]
pub mod office_search_dom;

#[cfg(test)]
#[path = "office_search_sandbox.rs"]
pub mod office_search_sandbox;

