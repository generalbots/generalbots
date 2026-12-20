//! Converted feature test module (was `ui-tests-batch-123` / `src/bin/ui_tests_batch_123/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "ingest_harness.rs"]
pub mod ingest_harness;

#[cfg(test)]
#[path = "ingest_fixture.rs"]
pub mod ingest_fixture;

#[cfg(test)]
#[path = "ingest_model.rs"]
pub mod ingest_model;

#[cfg(test)]
#[path = "ingest_state.rs"]
pub mod ingest_state;

#[cfg(test)]
#[path = "ingest_actions.rs"]
pub mod ingest_actions;

#[cfg(test)]
#[path = "ingest_sim_cells.rs"]
pub mod ingest_sim_cells;

#[cfg(test)]
#[path = "ingest_cells_logic.rs"]
pub mod ingest_cells_logic;

#[cfg(test)]
#[path = "ingest_preview_map.rs"]
pub mod ingest_preview_map;

#[cfg(test)]
#[path = "ingest_review.rs"]
pub mod ingest_review;

#[cfg(test)]
#[path = "ingest_batch_policy.rs"]
pub mod ingest_batch_policy;

#[cfg(test)]
#[path = "ingest_static.rs"]
pub mod ingest_static;

#[cfg(test)]
#[path = "sheet_large_harness.rs"]
pub mod sheet_large_harness;

#[cfg(test)]
#[path = "sheet_large_measure_js.rs"]
pub mod sheet_large_measure_js;

