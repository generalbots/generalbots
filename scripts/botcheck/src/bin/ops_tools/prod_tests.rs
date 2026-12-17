//! Offline tests for the #4160 production-readiness evidence model.
//!
//! Every case uses temporary files and stub command results; no database,
//! network or live drill is required.

use crate::prod::render_markdown;
use crate::prod_evidence::*;
use crate::prod_receipt::{ReceiptContext, ReceiptSource};
use crate::prod_summary::{deterministic_results, exit_code, summarize};
use crate::util::TempDir;
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) const COMMIT: &str = "1111111111111111111111111111111111111111";
pub(crate) const RUN_ID: &str = "4242";

static TEST_EVIDENCE: &[(&str, &str)] = &[("src/demo.rs", "required-marker")];
static TEST_SELFTESTS: &[&[&str]] = &[&["stub-self-test"]];
static TEST_CHECKS: &[&[&str]] = &[&["stub-check"]];
pub(crate) static DEMO_GATE: Gate = Gate {
    id: "demo",
    title: "demo gate",
    owner: 1,
    proves: "demo evidence is separated",
    evidence: TEST_EVIDENCE,
    requires: &[],
    self_tests: TEST_SELFTESTS,
    checks: TEST_CHECKS,
    execution: None,
    min_files: 1,
    ok_detail: "demo passed",
    fixed_detail: true,
};
pub(crate) static DEMO_EXEC_GATE: Gate = Gate {
    id: "demo-exec",
    title: "demo execution gate",
    owner: 1,
    proves: "demo execution receipt is verified",
    evidence: TEST_EVIDENCE,
    requires: &[],
    self_tests: TEST_SELFTESTS,
    checks: TEST_CHECKS,
    execution: Some(ExecutionSpec {
        kind: ExecutionKind::CiJobReceipt,
        job: "data-integrity",
        claim: "demo drill",
    }),
    min_files: 1,
    ok_detail: "demo passed",
    fixed_detail: true,
};
pub(crate) static SOURCE_GATE: Gate = Gate {
    id: "demo-source",
    title: "demo source-only gate",
    owner: 1,
    proves: "source presence is not a pass",
    evidence: TEST_EVIDENCE,
    requires: &[],
    self_tests: &[],
    checks: &[],
    execution: None,
    min_files: 1,
    ok_detail: "source only",
    fixed_detail: false,
};

pub(crate) struct Harness {
    pub(crate) checks: i64,
    pub(crate) failures: Vec<String>,
}

impl Harness {
    pub(crate) fn check(&mut self, condition: bool, label: &str) {
        self.checks += 1;
        if !condition {
            self.failures.push(label.to_string());
        }
    }
}

pub(crate) fn fixture(prefix: &str) -> Result<(TempDir, PathBuf), String> {
    let temp = TempDir::new(prefix).map_err(|error| error.to_string())?;
    let root = temp.path().to_path_buf();
    Ok((temp, root))
}

pub(crate) fn write_file(root: &Path, rel: &str, content: &str) -> Result<(), String> {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    fs::write(path, content).map_err(|error| error.to_string())
}

pub(crate) fn stub_pass(
    _gate: &'static Gate,
    steps: &'static [&'static [&'static str]],
    _root: &Path,
) -> StageResult {
    if steps.is_empty() {
        StageResult::not_required()
    } else {
        StageResult::new(PASS, "stub command passed")
    }
}

pub(crate) fn stub_fail(
    _gate: &'static Gate,
    _steps: &'static [&'static [&'static str]],
    _root: &Path,
) -> StageResult {
    StageResult::new(FAIL, "original stub failure")
}

pub(crate) fn context(receipts: Vec<ReceiptSource>) -> ReceiptContext {
    ReceiptContext::new(
        Some(COMMIT.to_string()),
        Some(RUN_ID.to_string()),
        receipts,
    )
}

pub(crate) fn ci_receipt(
    commit: &str,
    run_id: &str,
    conclusion: &str,
    migration: &str,
    restore: &str,
    tenancy: &str,
    counts: (i64, i64, i64, i64),
) -> ReceiptSource {
    ReceiptSource {
        label: "data-integrity.json".to_string(),
        value: Ok(json!({
            "schema": "production-readiness-receipt/1",
            "evidence_class": "ci-job",
            "job": "data-integrity",
            "commit": commit,
            "run_id": run_id,
            "job_conclusion": conclusion,
            "counts": {
                "migrations": counts.0,
                "tables": counts.1,
                "rows": counts.2,
                "tenant_probes": counts.3,
            },
            "results": {
                "migration": migration,
                "restore": restore,
                "tenancy": tenancy,
            },
        })),
    }
}

fn passing_receipt() -> ReceiptSource {
    ci_receipt(COMMIT, RUN_ID, "success", "pass", "pass", "pass", (137, 47, 1200, 84))
}

fn case_missing_marker(harness: &mut Harness) {
    let Ok((_temp, root)) = fixture("prod-missing-marker-") else {
        harness.failures.push("setup missing-marker failed".to_string());
        return;
    };
    let _ = write_file(&root, "src/demo.rs", "nothing here");
    let row = evaluate_gate_with(&DEMO_GATE, &root, &stub_pass, &context(Vec::new()));
    harness.check(row.source.status == GAP, "missing marker reports source GAP");
    harness.check(
        row.source.detail.contains("required-marker"),
        "missing marker is visible in detail",
    );
    harness.check(
        row.offline_check.status == PASS,
        "passing step is still reported separately",
    );
    harness.check(row.status == GAP, "missing marker is not an overall pass");
    harness.check(
        row.detail.contains("missing source evidence"),
        "overall detail shows missing source evidence",
    );
    let summary = summarize(&[row]);
    harness.check(
        summary.offline_checks_passing,
        "offline checks passed while source gap remains",
    );
}

fn case_source_present_execution_gap(harness: &mut Harness) {
    let Ok((_temp, root)) = fixture("prod-exec-gap-") else {
        harness.failures.push("setup exec-gap failed".to_string());
        return;
    };
    let _ = write_file(&root, "src/demo.rs", "required-marker");
    let row = evaluate_gate_with(&DEMO_EXEC_GATE, &root, &stub_pass, &context(Vec::new()));
    harness.check(row.source.status == PRESENT, "markers present -> PRESENT");
    harness.check(row.self_test.status == PASS, "self-test passed");
    harness.check(row.execution.status == GAP, "execution absent -> GAP");
    harness.check(row.status == GAP, "source-present/execution-gap is not PASS");
    harness.check(row.detail.contains("self-test=PASS"), "detail shows self-test PASS");
    harness.check(row.detail.contains("execution=GAP"), "detail shows execution GAP");
    let summary = summarize(&[row]);
    harness.check(summary.offline_checks_passing, "summary offline checks passing true");
    harness.check(
        !summary.execution_evidence_complete,
        "summary execution evidence incomplete",
    );
}

fn case_cancelled_drill(harness: &mut Harness) {
    for conclusion in ["cancelled", "skipped"] {
        let Ok((_temp, root)) = fixture("prod-cancelled-") else {
            harness.failures.push("setup cancelled failed".to_string());
            return;
        };
        let _ = write_file(&root, "src/demo.rs", "required-marker");
        let receipt = ci_receipt(COMMIT, RUN_ID, conclusion, "pass", "pass", "pass", (137, 47, 1200, 84));
        let row = evaluate_gate_with(
            &DEMO_EXEC_GATE,
            &root,
            &stub_pass,
            &context(vec![receipt]),
        );
        harness.check(row.self_test.status == PASS, "evaluator self-test passes");
        harness.check(row.execution.status == GAP, "cancelled/skipped drill unverified");
        harness.check(row.status == GAP, "cancelled/skipped drill not PASS");
        harness.check(
            row.detail.contains(conclusion) && row.detail.contains("unverified"),
            "detail names cancelled/skipped unverified drill",
        );
        harness.check(
            row.operator_exercise.status == GAP
                && row.operator_exercise.detail.contains("separate evidence class"),
            "CI receipt never satisfies operator exercise",
        );
    }
}

fn case_receipt_mismatch(harness: &mut Harness) {
    let other_commit = "2222222222222222222222222222222222222222";
    let Ok((_temp, root)) = fixture("prod-mismatch-") else {
        harness.failures.push("setup mismatch failed".to_string());
        return;
    };
    let _ = write_file(&root, "src/demo.rs", "required-marker");
    let commit_mismatch = ci_receipt(
        other_commit,
        RUN_ID,
        "success",
        "pass",
        "pass",
        "pass",
        (137, 47, 1200, 84),
    );
    let row = evaluate_gate_with(
        &DEMO_EXEC_GATE,
        &root,
        &stub_pass,
        &context(vec![commit_mismatch]),
    );
    harness.check(row.execution.status == GAP, "other-commit receipt ignored");
    harness.check(
        row.execution.detail.contains("commit mismatch")
            && row.execution.detail.contains("ignored"),
        "commit mismatch reason is clear",
    );
    let run_mismatch = ci_receipt(
        COMMIT,
        "9999",
        "success",
        "pass",
        "pass",
        "pass",
        (137, 47, 1200, 84),
    );
    let row = evaluate_gate_with(
        &DEMO_EXEC_GATE,
        &root,
        &stub_pass,
        &context(vec![run_mismatch]),
    );
    harness.check(row.execution.status == GAP, "other-run receipt ignored");
    harness.check(
        row.execution.detail.contains("run ID mismatch")
            && row.execution.detail.contains("ignored"),
        "run ID mismatch reason is clear",
    );
}

fn case_failed_tenancy(harness: &mut Harness) {
    let Ok((_temp, root)) = fixture("prod-tenancy-fail-") else {
        harness.failures.push("setup tenancy fail failed".to_string());
        return;
    };
    let _ = write_file(&root, "src/demo.rs", "required-marker");
    let receipt = ci_receipt(
        COMMIT,
        RUN_ID,
        "success",
        "pass",
        "pass",
        "fail",
        (137, 47, 1200, 84),
    );
    let row = evaluate_gate_with(
        &DEMO_EXEC_GATE,
        &root,
        &stub_pass,
        &context(vec![receipt]),
    );
    harness.check(row.execution.status == FAIL, "failed tenancy -> execution FAIL");
    harness.check(row.status == FAIL, "failed tenancy -> overall FAIL");
    harness.check(row.detail.contains("tenancy"), "failure detail names tenancy");
    let results = [row];
    let summary = summarize(&results);
    harness.check(summary.fail == 1, "summary counts the failure");
    harness.check(!summary.execution_evidence_complete, "execution incomplete");
    harness.check(exit_code(&summary, false) == 1, "exit code propagates failure");
    let table = crate::prod::table_text(&results);
    harness.check(table.contains("FAIL") && table.contains("tenancy"), "table shows failure");
    let json = crate::prod::as_ordered_json(&results, None).to_pretty();
    harness.check(
        json.contains("\"FAIL\": 1") && json.contains("tenancy"),
        "JSON shows failure",
    );
}

fn case_all_passing(harness: &mut Harness) {
    let Ok((_temp, root)) = fixture("prod-all-pass-") else {
        harness.failures.push("setup all-pass failed".to_string());
        return;
    };
    let _ = write_file(&root, "src/demo.rs", "required-marker");
    let row = evaluate_gate_with(
        &DEMO_EXEC_GATE,
        &root,
        &stub_pass,
        &context(vec![passing_receipt()]),
    );
    harness.check(row.status == PASS, "all evidence present and passing -> PASS");
    harness.check(row.source.status == PRESENT, "source PRESENT");
    harness.check(row.self_test.status == PASS, "self-test PASS");
    harness.check(row.offline_check.status == PASS, "offline check PASS");
    harness.check(row.execution.status == PASS, "execution PASS");
    harness.check(
        row.operator_exercise.status == GAP
            && row.operator_exercise.detail.contains("separate evidence class"),
        "CI fixture never completes the operator exercise",
    );
    let results = vec![row];
    let summary = summarize(&results);
    harness.check(summary.pass == 1, "exactly one pass per claim");
    harness.check(summary.fail == 0 && summary.gap == 0, "no fail or gap");
    harness.check(summary.offline_checks_passing, "offline checks passing");
    harness.check(summary.execution_evidence_complete, "execution evidence complete");
    harness.check(exit_code(&summary, false) == 0, "exit code zero");
    let json_once = crate::prod::as_ordered_json(&results, Some(&context(Vec::new()))).to_pretty();
    let json_twice = crate::prod::as_ordered_json(&results, Some(&context(Vec::new()))).to_pretty();
    harness.check(json_once == json_twice, "JSON stable on rerender");
    let table_once = crate::prod::table_text(&results);
    let table_twice = crate::prod::table_text(&results);
    harness.check(table_once == table_twice, "table stable on rerender");
    let deterministic = deterministic_results(&results);
    harness.check(
        deterministic
            .first()
            .map(|value| value.status == GAP)
            .unwrap_or(false),
        "committed markdown does not embed per-run receipt",
    );
    let markdown_once = render_markdown(&deterministic);
    let markdown_twice = render_markdown(&deterministic);
    harness.check(markdown_once == markdown_twice, "markdown stable on rerender");
}
pub fn self_test() -> i32 {
    let mut harness = Harness {
        checks: 0,
        failures: Vec::new(),
    };
    case_missing_marker(&mut harness);
    case_source_present_execution_gap(&mut harness);
    case_cancelled_drill(&mut harness);
    case_receipt_mismatch(&mut harness);
    case_failed_tenancy(&mut harness);
    case_all_passing(&mut harness);
    crate::prod_tests_extra::run(&mut harness);
    if harness.failures.is_empty() {
        println!("self-test: ok ({} checks)", harness.checks);
        0
    } else {
        for failure in &harness.failures {
            eprintln!("self-test FAIL: {}", failure);
        }
        1
    }
}

#[cfg(test)]
#[test]
fn production_readiness_offline_model() {
    assert_eq!(self_test(), 0);
}
