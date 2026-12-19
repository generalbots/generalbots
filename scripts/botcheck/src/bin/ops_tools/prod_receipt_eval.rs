//! Evaluation of allowlisted production-readiness receipts (#4160).

use crate::prod_evidence::{ExecutionSpec, Gate, StageResult, FAIL, GAP, PASS};
use crate::prod_receipt::{
    check_commit, check_run, classify, failed_result_names, short, unverified_result_names,
    ReceiptContext, ReceiptRecord, OPERATOR_CLASS, CI_CLASS,
};
use std::path::Path;

fn evaluate_ci(record: &ReceiptRecord, spec: &ExecutionSpec, context: &ReceiptContext) -> StageResult {
    if record.job != spec.job {
        return StageResult::new(
            GAP,
            format!(
                "receipt ignored: job `{}` is not the allowlisted `{}` job",
                record.job, spec.job
            ),
        );
    }
    if let Err(reason) = check_commit(context, &record.commit) {
        return StageResult::new(GAP, reason);
    }
    let run_id = record.run_id.as_deref().unwrap_or("");
    if let Err(reason) = check_run(context, run_id) {
        return StageResult::new(GAP, reason);
    }
    let conclusion = record
        .job_conclusion
        .as_deref()
        .unwrap_or("")
        .to_ascii_lowercase();
    let failed = failed_result_names(&record.results);
    match conclusion.as_str() {
        "success" => {}
        "failure" => {
            let extra = if failed.is_empty() {
                String::new()
            } else {
                format!("; failed results: {}", failed.join(", "))
            };
            return StageResult::new(
                FAIL,
                format!(
                    "data-integrity job #{} concluded failure at commit {}{}",
                    short(run_id),
                    short(&record.commit),
                    extra
                ),
            );
        }
        "cancelled" | "skipped" => {
            return StageResult::new(
                GAP,
                format!(
                    "data-integrity drill {} for run #{} at commit {} — execution unverified",
                    conclusion,
                    short(run_id),
                    short(&record.commit)
                ),
            );
        }
        other => {
            return StageResult::new(
                GAP,
                format!("receipt rejected: unknown job conclusion `{other}`"),
            );
        }
    }
    if !failed.is_empty() {
        return StageResult::new(
            FAIL,
            format!(
                "execution receipt failed {} for run #{} at commit {}",
                failed.join(", "),
                short(run_id),
                short(&record.commit)
            ),
        );
    }
    let unverified = unverified_result_names(&record.results);
    if !unverified.is_empty() {
        return StageResult::new(
            GAP,
            format!(
                "execution receipt has unverified {} result(s) for run #{} — drill unverified",
                unverified.join(", "),
                short(run_id)
            ),
        );
    }
    let mut zero: Vec<&str> = Vec::new();
    if record.counts.migrations <= 0 {
        zero.push("migrations");
    }
    if record.counts.tables <= 0 {
        zero.push("tables");
    }
    if record.counts.rows <= 0 {
        zero.push("rows");
    }
    if record.counts.tenant_probes <= 0 {
        zero.push("tenant_probes");
    }
    if !zero.is_empty() {
        return StageResult::new(
            GAP,
            format!(
                "execution receipt is missing nonzero check count(s): {}",
                zero.join(", ")
            ),
        );
    }
    StageResult::new(
        PASS,
        format!(
            "data-integrity job #{} at {} passed: migrations={}, restore={} tables/{} rows, tenancy={} probes",
            short(run_id),
            short(&record.commit),
            record.counts.migrations,
            record.counts.tables,
            record.counts.rows,
            record.counts.tenant_probes
        ),
    )
}

fn evaluate_operator(record: &ReceiptRecord, context: &ReceiptContext) -> StageResult {
    if record.job != "operator-quarterly-exercise" {
        return StageResult::new(
            GAP,
            format!("operator receipt ignored: job `{}` is not allowlisted", record.job),
        );
    }
    if let Err(reason) = check_commit(context, &record.commit) {
        return StageResult::new(GAP, reason);
    }
    let evidence_ref = record.evidence_ref.as_deref().unwrap_or("");
    if !(evidence_ref.starts_with("restricted:") || evidence_ref.starts_with("private:")) {
        return StageResult::new(
            GAP,
            "operator receipt rejected: evidence_ref must start with restricted: or private:",
        );
    }
    let failed = failed_result_names(&record.results);
    if !failed.is_empty() {
        return StageResult::new(
            FAIL,
            format!("operator exercise failed {} results", failed.join(", ")),
        );
    }
    let unverified = unverified_result_names(&record.results);
    if !unverified.is_empty() {
        return StageResult::new(
            GAP,
            format!("operator exercise has unverified {} result(s)", unverified.join(", ")),
        );
    }
    if record.counts.migrations <= 0
        || record.counts.tables <= 0
        || record.counts.rows <= 0
        || record.counts.tenant_probes <= 0
    {
        return StageResult::new(GAP, "operator exercise receipt has a zero check count");
    }
    let quarter = record.quarter.as_deref().unwrap_or("unknown");
    let _ = &record.operator;
    let _ = &record.completed_at;
    StageResult::new(
        PASS,
        format!("operator exercise {} verified ({})", quarter, evidence_ref),
    )
}

fn operator_rank(status: &str) -> u8 {
    match status {
        FAIL => 3,
        PASS => 2,
        GAP => 1,
        _ => 0,
    }
}

pub fn evaluate_execution(
    gate: &Gate,
    _root: &Path,
    context: &ReceiptContext,
) -> (StageResult, String, StageResult) {
    let spec = match gate.execution {
        Some(spec) => spec,
        None => {
            return (
                StageResult::not_required(),
                String::new(),
                StageResult::not_required(),
            )
        }
    };
    let mut gaps: Vec<String> = Vec::new();
    let mut fail_result: Option<StageResult> = None;
    let mut pass_result: Option<StageResult> = None;
    let mut operator_best = StageResult::new(
        GAP,
        "no quarterly operator exercise record supplied (separate evidence class; CI receipts never satisfy it)",
    );
    for source in &context.receipts {
        let value = match &source.value {
            Ok(value) => value,
            Err(error) => {
                gaps.push(format!("receipt ignored ({}): {}", source.label, error));
                continue;
            }
        };
        let record = match classify(value) {
            Ok(record) => record,
            Err(error) => {
                gaps.push(format!("receipt rejected ({}): {}", source.label, error));
                continue;
            }
        };
        if record.evidence_class == OPERATOR_CLASS {
            let candidate = evaluate_operator(&record, context);
            if operator_rank(candidate.status) > operator_rank(operator_best.status) {
                operator_best = candidate;
            }
            continue;
        }
        if record.evidence_class != CI_CLASS {
            gaps.push(format!(
                "receipt rejected ({}): unknown evidence class `{}`",
                source.label, record.evidence_class
            ));
            continue;
        }
        let candidate = evaluate_ci(&record, &spec, context);
        match candidate.status {
            FAIL => {
                if fail_result.is_none() {
                    fail_result = Some(candidate);
                }
            }
            PASS => {
                if pass_result.is_none() {
                    pass_result = Some(candidate);
                }
            }
            _ => gaps.push(candidate.detail),
        }
    }
    let execution = match (fail_result, pass_result) {
        (Some(failure), _) => failure,
        (None, Some(passed)) => passed,
        (None, None) => {
            if gaps.is_empty() {
                StageResult::new(
                    GAP,
                    format!(
                        "no allowlisted `{}` execution receipt for this run — drill unverified",
                        spec.job
                    ),
                )
            } else {
                StageResult::new(GAP, gaps.join("; "))
            }
        }
    };
    (execution, CI_CLASS.to_string(), operator_best)
}
