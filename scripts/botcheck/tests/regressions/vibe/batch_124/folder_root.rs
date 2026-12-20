//! Converted feature test module (was `ui-tests-batch-124` / `src/bin/ui_tests_batch_124/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "ingest_model.rs"]
pub mod ingest_model;

#[cfg(test)]
#[path = "ingest_fixture.rs"]
pub mod ingest_fixture;

#[cfg(test)]
#[path = "ingest_preview.rs"]
pub mod ingest_preview;

#[cfg(test)]
#[path = "measure_rust.rs"]
pub mod measure_rust;

#[cfg(test)]
#[path = "criteria.rs"]
pub mod criteria;

#[cfg(test)]
#[path = "vm.rs"]
pub mod vm;

#[cfg(test)]
#[path = "sheet_ocr_harness.rs"]
pub mod sheet_ocr_harness;

#[cfg(test)]
#[path = "confidence_gate.rs"]
pub mod confidence_gate;

#[cfg(test)]
#[path = "confidence_treatment.rs"]
pub mod confidence_treatment;

#[cfg(test)]
#[path = "pipeline_baseline.rs"]
pub mod pipeline_baseline;

