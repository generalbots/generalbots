//! Evidence model for the production-readiness report (#4160).
//!
//! Separates four things a gate used to conflate: required source files and
//! markers, checker self-tests, offline checks, and required execution
//! evidence. Source matches are `PRESENT`, missing/unverified evidence is
//! `GAP`, a failed check is `FAIL`, and `PASS` is only claimed for work that
//! actually ran.

use crate::prod_receipt::ReceiptContext;
use crate::prod_receipt_eval::evaluate_execution;
use std::fs;
use std::path::{Path, PathBuf};

pub const PASS: &str = "PASS";
pub const FAIL: &str = "FAIL";
pub const GAP: &str = "GAP";
pub const PRESENT: &str = "PRESENT";
pub const NOT_REQUIRED: &str = "NOT_REQUIRED";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ExecutionKind {
    CiJobReceipt,
}

#[derive(Clone, Copy)]
pub struct ExecutionSpec {
    pub kind: ExecutionKind,
    pub job: &'static str,
    pub claim: &'static str,
}

pub struct Gate {
    pub id: &'static str,
    pub title: &'static str,
    pub owner: i32,
    pub proves: &'static str,
    pub evidence: &'static [(&'static str, &'static str)],
    pub requires: &'static [&'static str],
    pub self_tests: &'static [&'static [&'static str]],
    pub checks: &'static [&'static [&'static str]],
    pub execution: Option<ExecutionSpec>,
    pub min_files: usize,
    pub ok_detail: &'static str,
    pub fixed_detail: bool,
}

#[derive(Clone)]
pub struct StageResult {
    pub status: &'static str,
    pub detail: String,
}

impl StageResult {
    pub fn new(status: &'static str, detail: impl Into<String>) -> Self {
        Self {
            status,
            detail: detail.into(),
        }
    }

    pub fn not_required() -> Self {
        Self::new(NOT_REQUIRED, "not required")
    }
}

#[derive(Clone)]
pub struct ResultRow {
    pub gate: &'static Gate,
    pub status: &'static str,
    pub detail: String,
    pub source: StageResult,
    pub self_test: StageResult,
    pub offline_check: StageResult,
    pub execution: StageResult,
    pub execution_class: String,
    pub operator_exercise: StageResult,
}

fn wildcard_match(pattern: &str, name: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let n: Vec<char> = name.chars().collect();
    let mut dp = vec![vec![false; n.len() + 1]; p.len() + 1];
    if let Some(row) = dp.first_mut() {
        if let Some(cell) = row.first_mut() {
            *cell = true;
        }
    }
    for i in 1..=p.len() {
        let pc = p[i - 1];
        if pc == '*' {
            let first = dp
                .get(i - 1)
                .and_then(|r| r.first())
                .copied()
                .unwrap_or(false);
            if let Some(cell) = dp.get_mut(i).and_then(|r| r.first_mut()) {
                *cell = first;
            }
        }
        for j in 1..=n.len() {
            let nc = n[j - 1];
            let val = if pc == '*' {
                dp.get(i - 1).and_then(|r| r.get(j)).copied().unwrap_or(false)
                    || dp.get(i).and_then(|r| r.get(j - 1)).copied().unwrap_or(false)
            } else {
                (pc == '?' || pc == nc)
                    && dp
                        .get(i - 1)
                        .and_then(|r| r.get(j - 1))
                        .copied()
                        .unwrap_or(false)
            };
            if let Some(cell) = dp.get_mut(i).and_then(|r| r.get_mut(j)) {
                *cell = val;
            }
        }
    }
    dp.get(p.len())
        .and_then(|r| r.get(n.len()))
        .copied()
        .unwrap_or(false)
}

fn walk_descendants(path: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            let child = entry.path();
            out.push(child.clone());
            if child.is_dir() {
                walk_descendants(&child, out);
            }
        }
    }
}

pub fn glob_paths(root: &Path, pattern: &str) -> Vec<PathBuf> {
    let segments: Vec<&str> = pattern.split('/').filter(|s| !s.is_empty()).collect();
    let mut current = vec![root.to_path_buf()];
    for segment in segments {
        let mut next = Vec::new();
        if segment == "**" {
            for base in std::mem::take(&mut current) {
                let mut found = Vec::new();
                walk_descendants(&base, &mut found);
                next.extend(found);
            }
        } else if segment.contains('*') || segment.contains('?') {
            for base in &current {
                if let Ok(entries) = fs::read_dir(base) {
                    for entry in entries.flatten() {
                        let name = entry.file_name().to_string_lossy().to_string();
                        if wildcard_match(segment, &name) {
                            next.push(entry.path());
                        }
                    }
                }
            }
        } else {
            for base in &current {
                let candidate = base.join(segment);
                if candidate.exists() {
                    next.push(candidate);
                }
            }
        }
        current = next;
    }
    current.sort();
    current.dedup();
    current
}

pub fn evaluate_source(gate: &Gate, root: &Path) -> StageResult {
    if gate.evidence.is_empty() && gate.requires.is_empty() {
        return StageResult::not_required();
    }
    let mut missing: Vec<String> = Vec::new();
    let mut matched: Vec<PathBuf> = Vec::new();
    for requirement in gate.requires {
        let path = root.join(requirement);
        if path.is_file() {
            matched.push(path);
        } else {
            missing.push((*requirement).to_string());
        }
    }
    for (pattern, marker) in gate.evidence {
        let mut hits = glob_paths(root, pattern);
        if !marker.is_empty() {
            hits.retain(|path| {
                fs::read_to_string(path)
                    .map(|text| text.contains(*marker))
                    .unwrap_or(false)
            });
        }
        if hits.len() < gate.min_files {
            let mut text = format!("{}× {}", gate.min_files, pattern);
            if !marker.is_empty() {
                text.push_str(&format!(" containing `{}`", marker));
            }
            missing.push(text);
        } else {
            matched.extend(hits);
        }
    }
    if !missing.is_empty() {
        return StageResult::new(
            GAP,
            format!("missing source evidence: {}", missing.join(", ")),
        );
    }
    let names = matched
        .iter()
        .take(4)
        .map(|path| {
            path.strip_prefix(root)
                .unwrap_or(path)
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect::<Vec<_>>()
        .join(", ");
    let more = if matched.len() > 4 {
        format!(" (+{})", matched.len() - 4)
    } else {
        String::new()
    };
    StageResult::new(PRESENT, format!("source present: {}{}", names, more))
}

fn combine_status(
    source: &StageResult,
    self_test: &StageResult,
    offline_check: &StageResult,
    execution: &StageResult,
) -> &'static str {
    if [source, self_test, offline_check, execution]
        .iter()
        .any(|stage| stage.status == FAIL)
    {
        return FAIL;
    }
    if [source, self_test, offline_check, execution]
        .iter()
        .any(|stage| stage.status == GAP)
    {
        return GAP;
    }
    if [self_test, offline_check, execution]
        .iter()
        .any(|stage| stage.status == PASS)
    {
        return PASS;
    }
    if source.status == PRESENT {
        return PRESENT;
    }
    GAP
}

fn compose_detail(
    gate: &Gate,
    status: &'static str,
    source: &StageResult,
    self_test: &StageResult,
    offline_check: &StageResult,
    execution: &StageResult,
) -> String {
    let ordered = [source, self_test, offline_check, execution];
    let primary = if status == FAIL || status == GAP {
        let mut parts: Vec<String> = Vec::new();
        for stage in ordered.iter() {
            if stage.status == status && !stage.detail.is_empty() {
                parts.push(stage.detail.clone());
            }
        }
        if parts.is_empty() {
            "required evidence unavailable".to_string()
        } else {
            parts.join("; ")
        }
    } else if status == PASS {
        if gate.fixed_detail && !gate.ok_detail.is_empty() {
            gate.ok_detail.to_string()
        } else {
            let fallback = if !gate.ok_detail.is_empty() {
                gate.ok_detail.to_string()
            } else {
                source.detail.clone()
            };
            [execution, offline_check, self_test]
                .iter()
                .find(|stage| stage.status == PASS && !stage.detail.is_empty())
                .map(|stage| stage.detail.clone())
                .unwrap_or(fallback)
        }
    } else if !gate.ok_detail.is_empty() {
        gate.ok_detail.to_string()
    } else {
        source.detail.clone()
    };
    let mut tags: Vec<String> = Vec::new();
    for (label, stage) in [
        ("source", source),
        ("self-test", self_test),
        ("offline-check", offline_check),
        ("execution", execution),
    ] {
        if stage.status != NOT_REQUIRED {
            tags.push(format!("{}={}", label, stage.status));
        }
    }
    if tags.is_empty() {
        primary
    } else {
        format!("{} [{}]", primary, tags.join(" "))
    }
}

pub fn rebuild_row(
    gate: &'static Gate,
    source: StageResult,
    self_test: StageResult,
    offline_check: StageResult,
    execution: StageResult,
    execution_class: String,
    operator_exercise: StageResult,
) -> ResultRow {
    let status = combine_status(&source, &self_test, &offline_check, &execution);
    let detail = compose_detail(
        gate,
        status,
        &source,
        &self_test,
        &offline_check,
        &execution,
    );
    ResultRow {
        gate,
        status,
        detail,
        source,
        self_test,
        offline_check,
        execution,
        execution_class,
        operator_exercise,
    }
}

pub fn evaluate_gate_with(
    gate: &'static Gate,
    root: &Path,
    run: &dyn Fn(&'static Gate, &'static [&'static [&'static str]], &Path) -> StageResult,
    context: &ReceiptContext,
) -> ResultRow {
    let source = evaluate_source(gate, root);
    let self_test = if gate.self_tests.is_empty() {
        StageResult::not_required()
    } else {
        run(gate, gate.self_tests, root)
    };
    let offline_check = if gate.checks.is_empty() {
        StageResult::not_required()
    } else {
        run(gate, gate.checks, root)
    };
    let (execution, execution_class, operator_exercise) =
        evaluate_execution(gate, root, context);
    rebuild_row(
        gate,
        source,
        self_test,
        offline_check,
        execution,
        execution_class,
        operator_exercise,
    )
}
