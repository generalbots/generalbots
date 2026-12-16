//! Rust ports of offline UI tests batch 13 (#3571, #3743, #3767, #4138).
//!
//! Mapped JavaScript tests (`scripts/botcheck/pending.txt` lines 97-104):
//!   - botui/tests/shared_link_timer.test.js
//!   - botui/tests/sheet_boot_resilience.test.js
//!   - botui/tests/sheet_modules.test.js
//!   - botui/tests/sheet_sort.test.js
//!   - botui/tests/sheet_sort_selection_scope.test.js
//!   - botui/tests/sheet_sort_ui.test.js
//!   - botui/tests/suggestion_authority.test.js
//!   - botui/tests/test_entry_paths.test.js
//!
//! The original assertions and fixtures live in these tests. DOM, timer,
//! fetch and spreadsheet module behavior are reimplemented in Rust instead of
//! spawning Node or Python.

fn main() {}

#[cfg(test)]
mod ui_tests_batch_13;
