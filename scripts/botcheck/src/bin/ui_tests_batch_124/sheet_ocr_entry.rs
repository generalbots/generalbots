//! Rust port of botui/ui/suite/tests/webtest-sheet-ocr.js.
//! Entry wrapper wiring for the OCR/scan-to-document characterization suite.

use super::support::{exists, find_index, require_text, suite};

const ENTRY: &str = "tests/webtest-sheet-ocr.js";
const HARNESS: &str = "tests/webtest-sheet-ocr/00_harness.js";
const GATE: &str = "tests/webtest-sheet-ocr/10_confidence_gate.js";
const TREATMENT: &str = "tests/webtest-sheet-ocr/20_confidence_treatment.js";
const BASELINE: &str = "tests/webtest-sheet-ocr/30_pipeline_baseline.js";
const BUG_PROOFS: &str = "tests/webtest-sheet-ocr/40_bug_proofs.js";

#[test]
fn sheet_ocr_entry_loads_harness_and_suites_in_order() {
    let entry = suite(ENTRY);
    require_text(&entry, "\"use strict\";", "strict entry");
    require_text(
        &entry,
        "var harness = require(\"./webtest-sheet-ocr/00_harness\");",
        "entry loads harness",
    );
    require_text(
        &entry,
        "require(\"./webtest-sheet-ocr/10_confidence_gate\");",
        "entry loads confidence gate suite",
    );
    require_text(
        &entry,
        "require(\"./webtest-sheet-ocr/20_confidence_treatment\");",
        "entry loads confidence treatment suite",
    );
    require_text(
        &entry,
        "require(\"./webtest-sheet-ocr/30_pipeline_baseline\");",
        "entry loads pipeline baseline suite",
    );
    require_text(
        &entry,
        "require(\"./webtest-sheet-ocr/40_bug_proofs\");",
        "entry loads bug proofs suite",
    );
    require_text(&entry, "harness.finish();", "entry finishes harness");

    let harness_at = find_index(&entry, "00_harness", "harness require");
    let gate_at = find_index(&entry, "10_confidence_gate", "gate require");
    let treatment_at = find_index(&entry, "20_confidence_treatment", "treatment require");
    let baseline_at = find_index(&entry, "30_pipeline_baseline", "baseline require");
    let bug_at = find_index(&entry, "40_bug_proofs", "bug proofs require");
    let finish_at = find_index(&entry, "harness.finish();", "finish call");
    assert!(harness_at < gate_at, "harness loads before suites");
    assert!(gate_at < treatment_at, "gate before treatment");
    assert!(treatment_at < baseline_at, "treatment before baseline");
    assert!(baseline_at < bug_at, "baseline before bug proofs");
    assert!(bug_at < finish_at, "finish runs after suites register");

    for rel in [ENTRY, HARNESS, GATE, TREATMENT, BASELINE, BUG_PROOFS] {
        let full = format!("botui/ui/suite/{rel}");
        assert!(exists(&full), "mapped JavaScript test must exist: {full}");
        assert!(!suite(rel).is_empty(), "mapped suite is non-empty: {rel}");
    }
}
