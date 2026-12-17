//! Extra offline production-readiness evidence cases (#4160).

use crate::prod_evidence::*;
use crate::prod_receipt::ReceiptSource;
use crate::prod_summary::summarize;
use crate::prod_tests::{
    ci_receipt, context, fixture, stub_fail, stub_pass, write_file, Harness, COMMIT, DEMO_EXEC_GATE,
    DEMO_GATE, RUN_ID, SOURCE_GATE,
};
use serde_json::json;
use std::fs;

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

fn data_integrity_job_block(workflow: &str) -> Option<String> {
    let mut lines: Vec<&str> = Vec::new();
    let mut in_job = false;
    for line in workflow.lines() {
        if line.starts_with("  data-integrity:") {
            in_job = true;
            continue;
        }
        if !in_job {
            continue;
        }
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        if !trimmed.is_empty() && indent <= 2 && !trimmed.starts_with('#') {
            break;
        }
        lines.push(line);
    }
    if in_job {
        Some(lines.join("\n"))
    } else {
        None
    }
}

fn step_ids(block: &str) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for line in block.lines() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("id:") {
            let id = rest.trim();
            if !id.is_empty() {
                ids.push(id.to_string());
            }
        }
    }
    ids
}

fn referenced_step_ids(block: &str) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    let mut rest = block;
    while let Some(index) = rest.find("steps.") {
        let after = &rest[index + "steps.".len()..];
        let end = after
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(after.len());
        let id = &after[..end];
        if !id.is_empty() && !ids.iter().any(|existing| existing == id) {
            ids.push(id.to_string());
        }
        rest = &after[end..];
    }
    ids
}

fn case_ci_receipt_wiring(harness: &mut Harness) {
    let root = crate::util::repo_root();
    let path = root.join(".github/workflows/ci.yml");
    let workflow = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            harness.failures.push(format!("cannot read ci.yml: {}", error));
            return;
        }
    };
    let block = match data_integrity_job_block(&workflow) {
        Some(block) => block,
        None => {
            harness.failures.push("data-integrity job block missing".to_string());
            return;
        }
    };
    let ids = step_ids(&block);
    for required in ["migrations", "integrity", "restore_selftest", "restore_drill"] {
        harness.check(
            ids.iter().any(|id| id == required),
            &format!("data-integrity step id `{}` exists", required),
        );
    }
    for referenced in referenced_step_ids(&block) {
        harness.check(
            ids.iter().any(|id| id == &referenced),
            &format!("receipt references existing step id `{}`", referenced),
        );
    }
    let migration_at = block.find("id: migrations").unwrap_or(usize::MAX);
    let receipt_at = block
        .find("name: Write production-readiness receipt (#4160)")
        .unwrap_or(0);
    harness.check(
        migration_at != usize::MAX && receipt_at > migration_at,
        "migration step is defined in data-integrity before the receipt producer",
    );
    harness.check(
        block.contains("MIGRATIONS_OUTCOME: ${{ steps.migrations.outcome }}")
            && block.contains("INTEGRITY_OUTCOME: ${{ steps.integrity.outcome }}")
            && block.contains("RESTORE_SELFTEST_OUTCOME: ${{ steps.restore_selftest.outcome }}")
            && block.contains("RESTORE_OUTCOME: ${{ steps.restore_drill.outcome }}"),
        "receipt producer reads all four data-integrity step outcomes",
    );
    harness.check(
        block.contains("s/^- tenant probes: \\([0-9][0-9]*\\),.*/\\1/p"),
        "receipt producer counts tenant probes from the first report field",
    );
}

fn case_committed_status_samples(harness: &mut Harness) {
    let root = crate::util::repo_root();
    for status in ["pass", "present", "gap", "fail"] {
        let rel = format!("ops/production-readiness-report-{}.example.json", status);
        let text = match fs::read_to_string(root.join(&rel)) {
            Ok(text) => text,
            Err(error) => {
                harness.failures.push(format!("missing sample {}: {}", rel, error));
                continue;
            }
        };
        let value = match serde_json::from_str::<serde_json::Value>(&text) {
            Ok(value) => value,
            Err(error) => {
                harness.failures.push(format!("sample {} is not JSON: {}", rel, error));
                continue;
            }
        };
        let expected = status.to_ascii_uppercase();
        harness.check(
            value.pointer("/checks/0/status").and_then(|v| v.as_str())
                == Some(expected.as_str()),
            &format!("sample {} carries its status", rel),
        );
        harness.check(
            !text.contains("postgres://")
                && !text.contains("postgresql://")
                && !text.contains("password=")
                && !text.contains("-----begin"),
            &format!("sample {} is redacted", rel),
        );
    }
    let ci_run = root.join("ops/production-readiness-ci-run.example.md");
    match fs::read_to_string(&ci_run) {
        Ok(text) => {
            harness.check(
                text.contains("prod-readiness-data-integrity-receipt")
                    && text.contains("prod-readiness-report")
                    && text.contains("operator_exercise"),
                "CI run example shows both artifacts and separate operator evidence",
            );
            harness.check(
                !text.contains("postgres://") && !text.contains("password="),
                "CI run example is redacted",
            );
        }
        Err(error) => harness.failures.push(format!("missing CI run sample: {}", error)),
    }
}

pub(crate) fn run(harness: &mut Harness) {
    case_source_only_present(harness);
    case_rejected_receipts(harness);
    case_ci_receipt_wiring(harness);
    case_committed_status_samples(harness);
}
