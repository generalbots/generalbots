//! Converted feature test module (was `ui-tests-batch-115` / `src/bin/ui_tests_batch_115/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "command_palette.rs"]
pub mod command_palette;

#[cfg(test)]
#[path = "universal_search.rs"]
pub mod universal_search;

#[cfg(test)]
#[path = "office_search_static_gaps.rs"]
pub mod office_search_static_gaps;

#[cfg(test)]
#[path = "office_translate_entry.rs"]
pub mod office_translate_entry;

#[cfg(test)]
#[path = "translate_harness.rs"]
pub mod translate_harness;

#[cfg(test)]
#[path = "translate_runtime.rs"]
pub mod translate_runtime;

#[cfg(test)]
#[path = "glossary_variant_runtime.rs"]
pub mod glossary_variant_runtime;

#[cfg(test)]
#[path = "translate_static_gaps.rs"]
pub mod translate_static_gaps;

