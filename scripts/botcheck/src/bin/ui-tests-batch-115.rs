//! Rust ports for pending BotUI regressions (batch 115).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/webtest-office-search/10_command_palette.js
//!   - botui/ui/suite/tests/webtest-office-search/11_universal_search.js
//!   - botui/ui/suite/tests/webtest-office-search/20_static_gaps.js
//!   - botui/ui/suite/tests/webtest-office-translate.js
//!   - botui/ui/suite/tests/webtest-office-translate/00_harness.js
//!   - botui/ui/suite/tests/webtest-office-translate/10_translate_runtime.js
//!   - botui/ui/suite/tests/webtest-office-translate/20_glossary_variant_runtime.js
//!   - botui/ui/suite/tests/webtest-office-translate/30_static_gaps.js

#[cfg(test)]
#[path = "ui_tests_batch_115/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_115/command_palette.rs"]
mod command_palette;

#[cfg(test)]
#[path = "ui_tests_batch_115/universal_search.rs"]
mod universal_search;

#[cfg(test)]
#[path = "ui_tests_batch_115/office_search_static_gaps.rs"]
mod office_search_static_gaps;

#[cfg(test)]
#[path = "ui_tests_batch_115/office_translate_entry.rs"]
mod office_translate_entry;

#[cfg(test)]
#[path = "ui_tests_batch_115/translate_harness.rs"]
mod translate_harness;

#[cfg(test)]
#[path = "ui_tests_batch_115/translate_runtime.rs"]
mod translate_runtime;

#[cfg(test)]
#[path = "ui_tests_batch_115/glossary_variant_runtime.rs"]
mod glossary_variant_runtime;

#[cfg(test)]
#[path = "ui_tests_batch_115/translate_static_gaps.rs"]
mod translate_static_gaps;

fn main() {
    println!(
        "ui-tests-batch-115 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-115"
    );
}
