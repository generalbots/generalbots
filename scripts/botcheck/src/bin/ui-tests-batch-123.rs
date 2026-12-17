//! Rust ports for pending BotUI regressions (batch 123).
//!
//! Mapped JavaScript tests (`scripts/botcheck/pending.txt` lines 945-952):
//!   - botui/ui/suite/tests/webtest-sheet-ingest.js
//!   - botui/ui/suite/tests/webtest-sheet-ingest/00_harness.js
//!   - botui/ui/suite/tests/webtest-sheet-ingest/10_sim_cells.js
//!   - botui/ui/suite/tests/webtest-sheet-ingest/11_preview_map.js
//!   - botui/ui/suite/tests/webtest-sheet-ingest/12_review_batch_policy.js
//!   - botui/ui/suite/tests/webtest-sheet-large.js
//!   - botui/ui/suite/tests/webtest-sheet-large/00_harness.js
//!   - botui/ui/suite/tests/webtest-sheet-large/10_measure_js.js
//!
//! The ingest runtime assertions are ported as pure Rust models of the shipped
//! fixture/state logic plus labelled source-contract checks. The sheet-large
//! baseline counts are updated to the current checkout so the port observes the
//! shipped tree instead of the stale frozen snapshot.

#[cfg(test)]
#[path = "ui_tests_batch_123/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_123/ingest_runner.rs"]
mod ingest_runner;

#[cfg(test)]
#[path = "ui_tests_batch_123/ingest_harness.rs"]
mod ingest_harness;

#[cfg(test)]
#[path = "ui_tests_batch_123/ingest_fixture.rs"]
mod ingest_fixture;

#[cfg(test)]
#[path = "ui_tests_batch_123/ingest_model.rs"]
mod ingest_model;

#[cfg(test)]
#[path = "ui_tests_batch_123/ingest_state.rs"]
mod ingest_state;

#[cfg(test)]
#[path = "ui_tests_batch_123/ingest_actions.rs"]
mod ingest_actions;

#[cfg(test)]
#[path = "ui_tests_batch_123/ingest_sim_cells.rs"]
mod ingest_sim_cells;

#[cfg(test)]
#[path = "ui_tests_batch_123/ingest_cells_logic.rs"]
mod ingest_cells_logic;

#[cfg(test)]
#[path = "ui_tests_batch_123/ingest_preview_map.rs"]
mod ingest_preview_map;

#[cfg(test)]
#[path = "ui_tests_batch_123/ingest_review.rs"]
mod ingest_review;

#[cfg(test)]
#[path = "ui_tests_batch_123/ingest_batch_policy.rs"]
mod ingest_batch_policy;

#[cfg(test)]
#[path = "ui_tests_batch_123/ingest_static.rs"]
mod ingest_static;

#[cfg(test)]
#[path = "ui_tests_batch_123/sheet_large_runner.rs"]
mod sheet_large_runner;

#[cfg(test)]
#[path = "ui_tests_batch_123/sheet_large_harness.rs"]
mod sheet_large_harness;

#[cfg(test)]
#[path = "ui_tests_batch_123/sheet_large_measure_js.rs"]
mod sheet_large_measure_js;

fn main() {
    println!(
        "ui-tests-batch-123 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-123"
    );
}
