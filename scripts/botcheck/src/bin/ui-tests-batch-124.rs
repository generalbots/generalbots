//! Rust ports for pending BotUI regressions (batch 124).
//!
//! Mapped JavaScript tests (scripts/botcheck/pending.txt lines 953-960):
//!   - botui/ui/suite/tests/webtest-sheet-large/11_measure_rust.js
//!   - botui/ui/suite/tests/webtest-sheet-large/20_criteria.js
//!   - botui/ui/suite/tests/webtest-sheet-large/30_vm.js
//!   - botui/ui/suite/tests/webtest-sheet-ocr.js
//!   - botui/ui/suite/tests/webtest-sheet-ocr/00_harness.js
//!   - botui/ui/suite/tests/webtest-sheet-ocr/10_confidence_gate.js
//!   - botui/ui/suite/tests/webtest-sheet-ocr/20_confidence_treatment.js
//!   - botui/ui/suite/tests/webtest-sheet-ocr/30_pipeline_baseline.js
//!
//! These ports use std/regex/serde_json only. The original files execute the
//! shipped JS modules inside Node `vm`; this port must not spawn Node or a JS
//! VM, so runtime assertions are pinned to the shipped source contracts and
//! mirrored by pure-Rust fixture models where practical. Runtime execution of
//! the original Node harnesses remains a reported gap.

#[cfg(test)]
#[path = "ui_tests_batch_124/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_124/ingest_model.rs"]
mod ingest_model;

#[cfg(test)]
#[path = "ui_tests_batch_124/ingest_fixture.rs"]
mod ingest_fixture;

#[cfg(test)]
#[path = "ui_tests_batch_124/ingest_preview.rs"]
mod ingest_preview;

#[cfg(test)]
#[path = "ui_tests_batch_124/measure_rust.rs"]
mod measure_rust;

#[cfg(test)]
#[path = "ui_tests_batch_124/criteria.rs"]
mod criteria;

#[cfg(test)]
#[path = "ui_tests_batch_124/vm.rs"]
mod vm;

#[cfg(test)]
#[path = "ui_tests_batch_124/sheet_ocr_entry.rs"]
mod sheet_ocr_entry;

#[cfg(test)]
#[path = "ui_tests_batch_124/sheet_ocr_harness.rs"]
mod sheet_ocr_harness;

#[cfg(test)]
#[path = "ui_tests_batch_124/confidence_gate.rs"]
mod confidence_gate;

#[cfg(test)]
#[path = "ui_tests_batch_124/confidence_treatment.rs"]
mod confidence_treatment;

#[cfg(test)]
#[path = "ui_tests_batch_124/pipeline_baseline.rs"]
mod pipeline_baseline;

fn main() {
    println!(
        "ui-tests-batch-124 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-124"
    );
}
