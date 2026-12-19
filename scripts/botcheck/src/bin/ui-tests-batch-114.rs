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
#[path = "ui_tests_batch_114/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_114/office_large_sheet.rs"]
mod office_large_sheet;

#[cfg(test)]
#[path = "ui_tests_batch_114/office_large_slides.rs"]
mod office_large_slides;

#[cfg(test)]
#[path = "ui_tests_batch_114/office_large_docs_vm.rs"]
mod office_large_docs_vm;

#[cfg(test)]
#[path = "ui_tests_batch_114/office_large_matrix.rs"]
mod office_large_matrix;

#[cfg(test)]
#[path = "ui_tests_batch_114/office_search_runner.rs"]
mod office_search_runner;

#[cfg(test)]
#[path = "ui_tests_batch_114/office_search_harness.rs"]
mod office_search_harness;

#[cfg(test)]
#[path = "ui_tests_batch_114/office_search_dom.rs"]
mod office_search_dom;

#[cfg(test)]
#[path = "ui_tests_batch_114/office_search_sandbox.rs"]
mod office_search_sandbox;

fn main() {
    println!(
        "ui-tests-batch-114 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-114"
    );
}
