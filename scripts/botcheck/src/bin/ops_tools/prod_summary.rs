//! Summary and deterministic-render helpers for production readiness (#4160).

use crate::prod_evidence::{
    rebuild_row, ResultRow, StageResult, FAIL, GAP, NOT_REQUIRED, PASS, PRESENT,
};

pub struct Summary {
    pub pass: usize,
    pub fail: usize,
    pub gap: usize,
    pub present: usize,
    pub offline_total: usize,
    pub offline_passed: usize,
    pub offline_failed: usize,
    pub offline_gap: usize,
    pub offline_checks_passing: bool,
    pub execution_required: usize,
    pub execution_verified: usize,
    pub execution_failed: usize,
    pub execution_gap: usize,
    pub execution_evidence_complete: bool,
}

pub fn summarize(results: &[ResultRow]) -> Summary {
    let mut summary = Summary {
        pass: 0,
        fail: 0,
        gap: 0,
        present: 0,
        offline_total: 0,
        offline_passed: 0,
        offline_failed: 0,
        offline_gap: 0,
        offline_checks_passing: true,
        execution_required: 0,
        execution_verified: 0,
        execution_failed: 0,
        execution_gap: 0,
        execution_evidence_complete: true,
    };
    for row in results {
        match row.status {
            PASS => summary.pass += 1,
            FAIL => summary.fail += 1,
            GAP => summary.gap += 1,
            PRESENT => summary.present += 1,
            _ => summary.gap += 1,
        }
        for stage in [&row.self_test, &row.offline_check] {
            if stage.status == NOT_REQUIRED {
                continue;
            }
            summary.offline_total += 1;
            match stage.status {
                PASS => summary.offline_passed += 1,
                FAIL => {
                    summary.offline_failed += 1;
                    summary.offline_checks_passing = false;
                }
                _ => {
                    summary.offline_gap += 1;
                    summary.offline_checks_passing = false;
                }
            }
        }
        if row.gate.execution.is_some() {
            summary.execution_required += 1;
            match row.execution.status {
                PASS => summary.execution_verified += 1,
                FAIL => {
                    summary.execution_failed += 1;
                    summary.execution_evidence_complete = false;
                }
                _ => {
                    summary.execution_gap += 1;
                    summary.execution_evidence_complete = false;
                }
            }
        }
    }
    summary
}

pub fn rollup_status(results: &[ResultRow], gate_ids: &[&str]) -> &'static str {
    let statuses: Vec<&'static str> = results
        .iter()
        .filter(|row| gate_ids.contains(&row.gate.id))
        .map(|row| row.status)
        .collect();
    if statuses.is_empty() {
        return GAP;
    }
    if statuses.contains(&FAIL) {
        return FAIL;
    }
    if statuses.contains(&GAP) {
        return GAP;
    }
    if statuses.contains(&PRESENT) {
        return PRESENT;
    }
    PASS
}

pub fn deterministic_results(results: &[ResultRow]) -> Vec<ResultRow> {
    results
        .iter()
        .map(|row| {
            if row.gate.execution.is_some() {
                let execution = StageResult::new(
                    GAP,
                    "execution evidence is required per run — see the CI summary/artifact",
                );
                return rebuild_row(
                    row.gate,
                    row.source.clone(),
                    row.self_test.clone(),
                    row.offline_check.clone(),
                    execution,
                    row.execution_class.clone(),
                    row.operator_exercise.clone(),
                );
            }
            if row.gate.id == "security-scan" && row.offline_check.status != FAIL {
                let offline = StageResult::new(
                    GAP,
                    "local scan execution is current-run evidence only; workflow wiring is present",
                );
                return rebuild_row(
                    row.gate,
                    row.source.clone(),
                    row.self_test.clone(),
                    offline,
                    row.execution.clone(),
                    row.execution_class.clone(),
                    row.operator_exercise.clone(),
                );
            }
            row.clone()
        })
        .collect()
}

pub fn exit_code(summary: &Summary, require_execution: bool) -> i32 {
    if summary.fail > 0 || (require_execution && !summary.execution_evidence_complete) {
        1
    } else {
        0
    }
}
