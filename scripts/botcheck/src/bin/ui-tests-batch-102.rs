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
#[path = "ui_tests_batch_102/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_102/host.rs"]
mod host;

#[cfg(test)]
#[path = "ui_tests_batch_102/zip.rs"]
mod zip;

#[cfg(test)]
#[path = "ui_tests_batch_102/zip_tests.rs"]
mod zip_tests;

#[cfg(test)]
#[path = "ui_tests_batch_102/features.rs"]
mod features;

#[cfg(test)]
#[path = "ui_tests_batch_102/corpus.rs"]
mod corpus;

#[cfg(test)]
#[path = "ui_tests_batch_102/tour_dom.rs"]
mod tour_dom;

#[cfg(test)]
#[path = "ui_tests_batch_102/tour_model.rs"]
mod tour_model;

#[cfg(test)]
#[path = "ui_tests_batch_102/tour_app_scope.rs"]
mod tour_app_scope;

#[cfg(test)]
#[path = "ui_tests_batch_102/undo_engine.rs"]
mod undo_engine;

#[cfg(test)]
#[path = "ui_tests_batch_102/collab_offline.rs"]
mod collab_offline;

#[cfg(test)]
#[path = "ui_tests_batch_102/collab_anchors.rs"]
mod collab_anchors;

#[cfg(test)]
#[path = "ui_tests_batch_102/office_per_user_undo.rs"]
mod office_per_user_undo;

#[cfg(test)]
#[path = "ui_tests_batch_102/sheet_recalc_report.rs"]
mod sheet_recalc_report;

fn main() {
    println!(
        "ui-tests-batch-102 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-102"
    );
}
