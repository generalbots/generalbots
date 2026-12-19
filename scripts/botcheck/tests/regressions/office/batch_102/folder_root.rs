//! Converted feature test module (was `ui-tests-batch-102` / `src/bin/ui_tests_batch_102/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports for pending BotUI regressions (batch 102).
//!
//! Mapped JavaScript tests (botui/ui/suite/tests/webtest-office-fidelity/):
//!   - 00_harness.js -> support.rs
//!   - 01_host.js -> host.rs
//!   - 02_zip.js -> zip.rs
//!   - 03_features.js -> features.rs
//!   - 04_corpus.js -> corpus.rs
//!   - 100_tour_app_scope.js -> tour_app_scope.rs
//!   - 101_office_per_user_undo.js -> office_per_user_undo.rs (undo_engine.rs)
//!   - 102_sheet_recalc_report.js -> sheet_recalc_report.rs

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "host.rs"]
pub mod host;

#[cfg(test)]
#[path = "zip.rs"]
pub mod zip;

#[cfg(test)]
#[path = "zip_tests.rs"]
pub mod zip_tests;

#[cfg(test)]
#[path = "features.rs"]
pub mod features;

#[cfg(test)]
#[path = "corpus.rs"]
pub mod corpus;

#[cfg(test)]
#[path = "tour_dom.rs"]
pub mod tour_dom;

#[cfg(test)]
#[path = "tour_model.rs"]
pub mod tour_model;

#[cfg(test)]
#[path = "tour_app_scope.rs"]
pub mod tour_app_scope;

#[cfg(test)]
#[path = "undo_engine.rs"]
pub mod undo_engine;

#[cfg(test)]
#[path = "collab_offline.rs"]
pub mod collab_offline;

#[cfg(test)]
#[path = "collab_anchors.rs"]
pub mod collab_anchors;

#[cfg(test)]
#[path = "office_per_user_undo.rs"]
pub mod office_per_user_undo;

#[cfg(test)]
#[path = "sheet_recalc_report.rs"]
pub mod sheet_recalc_report;

