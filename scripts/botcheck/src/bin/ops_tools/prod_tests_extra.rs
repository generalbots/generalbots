//! Extra offline production-readiness evidence cases (#4160).

use crate::prod_evidence::*;
use crate::prod_receipt::ReceiptSource;
use crate::prod_summary::summarize;
use crate::prod_tests::{
    ci_receipt, context, fixture, stub_fail, stub_pass, write_file, Harness, COMMIT, DEMO_EXEC_GATE,
    DEMO_GATE, RUN_ID, SOURCE_GATE,
};
use serde_json::json;

pub(crate) fn case_source_only_present(harness: &mut Harness) {
    let Ok((_temp, root)) = fixture("prod-source-only-") else {
        harness.failures.push("setup source-only failed".to_string());
        return;
    };
    let _ = write_file(&root, "src/demo.rs", "required-marker");
    let row = evaluate_gate_with(&SOURCE_GATE, &root, &stub_pass, &context(Vec::new()));
    harness.check(row.status == PRESENT, "source-only gate is PRESENT");
    harness.check(row.status != PASS, "source-only gate is never PASS");
    let summary = summarize(&[row]);
    harness.check(summary.present == 1 && summary.pass == 0, "summary separates PRESENT");
}

pub(crate) fn case_rejected_receipts(harness: &mut Harness) {
    let Ok((_temp, root)) = fixture("prod-rejected-") else {
        harness.failures.push("setup rejected failed".to_string());
        return;
    };
    let _ = write_file(&root, "src/demo.rs", "required-marker");
    let mut value = json!({
        "schema": "production-readiness-receipt/1",
        "evidence_class": "ci-job",
        "job": "data-integrity",
        "commit": COMMIT,
        "run_id": RUN_ID,
        "job_conclusion": "success",
        "counts": {"migrations": 137, "tables": 47, "rows": 1200, "tenant_probes": 84},
        "results": {"migration": "pass", "restore": "pass", "tenancy": "pass"},
    });
    if let Some(map) = value.as_object_mut() {
        map.insert(
            "raw_log".to_string(),
            json!("postgres://user:secret@db/botserver secret tenant record"),
        );
    }
    let bad = ReceiptSource {
        label: "bad.json".to_string(),
        value: Ok(value),
    };
    let row = evaluate_gate_with(
        &DEMO_EXEC_GATE,
        &root,
        &stub_pass,
        &context(vec![bad]),
    );
    harness.check(row.execution.status == GAP, "non-allowlisted receipt rejected");
    harness.check(
        row.execution.detail.contains("non-allowlisted field `raw_log`"),
        "rejection names the field",
    );
    harness.check(
        !row.detail.contains("secret") && !row.detail.contains("postgres://"),
        "receipt secret must not leak into report",
    );
    let zero = ci_receipt(COMMIT, RUN_ID, "success", "pass", "pass", "pass", (0, 0, 0, 0));
    let row = evaluate_gate_with(
        &DEMO_EXEC_GATE,
        &root,
        &stub_pass,
        &context(vec![zero]),
    );
    harness.check(row.execution.status == GAP, "zero check counts stay GAP");
    harness.check(
        row.detail.contains("nonzero"),
        "zero count gap is explained",
    );
    let failed_job = ci_receipt(
        COMMIT,
        RUN_ID,
        "failure",
        "pass",
        "pass",
        "pass",
        (137, 47, 1200, 84),
    );
    let row = evaluate_gate_with(
        &DEMO_EXEC_GATE,
        &root,
        &stub_pass,
        &context(vec![failed_job]),
    );
    harness.check(row.status == FAIL, "failed job conclusion propagates FAIL");
    let failed_step = evaluate_gate_with(
        &DEMO_GATE,
        &root,
        &stub_fail,
        &context(Vec::new()),
    );
    harness.check(failed_step.status == FAIL, "failed command is FAIL");
    harness.check(
        failed_step.detail.contains("original stub failure"),
        "original failure detail is preserved",
    );
}

pub(crate) fn run(harness: &mut Harness) {
    case_source_only_present(harness);
    case_rejected_receipts(harness);
}
