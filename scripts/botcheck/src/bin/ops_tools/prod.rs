//! Production-readiness gate runner (#2121, #4160).
//!
//! The report separates required source evidence, checker self-tests, offline
//! checks and required execution receipts. Committed Markdown is deterministic;
//! current-run receipts are rendered only into the CI table/JSON summary.

use super::util::{normalize_long_equals, repo_root, take_value, OJson};
use crate::prod_evidence::*;
use crate::prod_receipt::{load_receipt_files, ReceiptContext};
use crate::prod_summary::{deterministic_results, exit_code, rollup_status, summarize};
use regex::Regex;
use std::collections::BTreeSet;
use std::env;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const EPIC: i32 = 2121;
const TIMEOUT_SECS: u64 = 300;
const SECURITY_SCANS: [&str; 6] = [
    "cargo-deny",
    "osv-scanner",
    "gitleaks",
    "pip-audit",
    "syft",
    "actionlint",
];
const DOC: &str = "botbook/src/10-configuration-deployment/production-readiness.md";
const GITLEAKS_STEP: &[&[&str]] = &[&[
    "gitleaks",
    "detect",
    "--no-git",
    "--no-banner",
    "--redact",
]];

static GATES: &[Gate] = &[
    Gate {
        id: "security-auth",
        title: "JWT claims are signature-verified before they pick a tenant",
        owner: 2112,
        proves: "A forged/`alg=none` token cannot select another tenant's branch",
        evidence: &[(
            "botserver/crates/botsecurity-core/src/scope.rs",
            "fn a_forged_signature_cannot_select_a_branch",
        )],
        requires: &[],
        self_tests: &[],
        checks: &[],
        execution: None,
        min_files: 1,
        ok_detail: "regression test present (unit-tests job execution is not verified here)",
        fixed_detail: false,
    },
    Gate {
        id: "security-webhooks",
        title: "WhatsApp/Teams inbound requests prove their origin",
        owner: 2113,
        proves: "An unauthenticated POST cannot create a bot turn",
        evidence: &[
            (
                "botserver/crates/botwhatsapp/src/utils_tests.rs",
                "fn a_published_vector_verifies",
            ),
            (
                "botserver/crates/botmsteams/src/auth/tests.rs",
                "async fn a_tampered_body_is_rejected",
            ),
        ],
        requires: &[],
        self_tests: &[],
        checks: &[],
        execution: None,
        min_files: 1,
        ok_detail: "regression tests present (unit-tests job execution is not verified here)",
        fixed_detail: false,
    },
    Gate {
        id: "webhook-auth",
        title: "Every inbound channel webhook fails closed when its secret is unset",
        owner: 2142,
        proves: "An unset or wrong secret refuses the delivery; no channel accepts unsigned POSTs",
        evidence: &[
            (
                "botserver/crates/bottelegram/src/webhook_gate_tests.rs",
                "fn an_unconfigured_secret_fails_closed",
            ),
            (
                "botserver/crates/botinstagram/src/auth_tests.rs",
                "fn an_unconfigured_app_secret_fails_closed",
            ),
        ],
        requires: &[],
        self_tests: &[&[
            "cargo",
            "run",
            "--locked",
            "--quiet",
            "--manifest-path",
            "scripts/botcheck/Cargo.toml",
            "--no-default-features",
            "--features",
            "tools",
            "--bin",
            "check-webhook-auth",
            "--",
            "--self-test",
        ]],
        checks: &[&[
            "cargo",
            "run",
            "--locked",
            "--quiet",
            "--manifest-path",
            "scripts/botcheck/Cargo.toml",
            "--no-default-features",
            "--features",
            "tools",
            "--bin",
            "check-webhook-auth",
        ]],
        execution: None,
        min_files: 1,
        ok_detail: "every inbound route verified (or allowlisted); unset secrets refuse deliveries",
        fixed_detail: true,
    },
    Gate {
        id: "security-mfa",
        title: "TOTP enrollment and verification share one secret encoding",
        owner: 2114,
        proves: "A code from the QR secret is accepted by the server",
        evidence: &[(
            "botserver/crates/botsecurity-auth/src/mfa/totp_tests.rs",
            "fn a_code_from_the_qr_secret_verifies_on_the_server",
        )],
        requires: &[],
        self_tests: &[],
        checks: &[],
        execution: None,
        min_files: 1,
        ok_detail: "regression test present (unit-tests job execution is not verified here)",
        fixed_detail: false,
    },
    Gate {
        id: "slo-check",
        title: "SLOs are defined, instrumented and gated",
        owner: 2115,
        proves: "A latency/error/cost regression fails instead of shipping silently",
        evidence: &[],
        requires: &["ops/slo.yaml", "perf/baselines/local-mock.json"],
        self_tests: &[&[
            "cargo",
            "run",
            "--locked",
            "--quiet",
            "--manifest-path",
            "scripts/botcheck/Cargo.toml",
            "--no-default-features",
            "--features",
            "tools",
            "--bin",
            "check-slo",
            "--",
            "--self-test",
        ]],
        checks: &[&[
            "cargo",
            "run",
            "--locked",
            "--quiet",
            "--manifest-path",
            "scripts/botcheck/Cargo.toml",
            "--no-default-features",
            "--features",
            "tools",
            "--bin",
            "check-slo",
            "--",
            "--snapshot",
            "perf/baselines/local-mock.json",
        ]],
        execution: None,
        min_files: 1,
        ok_detail: "SLO definitions and snapshot gate passed",
        fixed_detail: true,
    },
    Gate {
        id: "ops-runbooks",
        title: "Operational runbooks exist for the on-call surface",
        owner: 2116,
        proves: "Analytics console, error budgets and runbooks are operable, not prose",
        evidence: &[(
            "botbook/src/10-configuration-deployment/operations/runbook-*.md",
            "",
        )],
        requires: &[],
        self_tests: &[],
        checks: &[],
        execution: None,
        min_files: 6,
        ok_detail: "six runbooks published",
        fixed_detail: false,
    },
    Gate {
        id: "data-restore",
        title: "Restore drill proves migrations, tenancy and recovery together",
        owner: 2117,
        proves: "A production-like restore boots, stays tenant-isolated and the exercise evaluator fails closed",
        evidence: &[
            ("bottest/tests/integration/data_integrity/restore.rs", ""),
            ("bottest/tests/integration/data_integrity/isolation.rs", ""),
            ("scripts/restore_drill.sh", "gb_restore_drill_"),
            ("scripts/botcheck/src/bin/recovery-tools.rs", "cross-tenant"),
            ("scripts/botcheck/src/bin/recovery-tools.rs", "manifest only"),
        ],
        requires: &[],
        self_tests: &[
            &[
                "cargo",
                "run",
                "--locked",
                "--quiet",
                "--manifest-path",
                "scripts/botcheck/Cargo.toml",
                "--no-default-features",
                "--features",
                "tools",
                "--bin",
                "recovery-tools",
                "--",
                "recovery_exercise",
                "--self-test",
            ],
            &[
                "cargo",
                "run",
                "--locked",
                "--quiet",
                "--manifest-path",
                "scripts/botcheck/Cargo.toml",
                "--no-default-features",
                "--features",
                "tools",
                "--bin",
                "recovery-tools",
                "--",
                "restore_drill_checks",
                "--self-test",
            ],
        ],
        checks: &[],
        execution: Some(ExecutionSpec {
            kind: ExecutionKind::CiJobReceipt,
            job: "data-integrity",
            claim: "migration + restore + tenancy drill",
        }),
        min_files: 1,
        ok_detail: "pg_dump/pg_restore drill: migrations, row counts + tenant probes (data-integrity job)",
        fixed_detail: false,
    },
    Gate {
        id: "release-version",
        title: "One version everywhere, and the tag is applied to the build",
        owner: 2118,
        proves: "A tag and `/api/product.version` cannot disagree",
        evidence: &[],
        requires: &[],
        self_tests: &[&[
            "cargo",
            "run",
            "--locked",
            "--quiet",
            "--manifest-path",
            "scripts/botcheck/Cargo.toml",
            "--no-default-features",
            "--features",
            "tools,audit",
            "--bin",
            "content-tools",
            "--",
            "release_version",
            "selftest",
        ]],
        checks: &[&[
            "cargo",
            "run",
            "--locked",
            "--quiet",
            "--manifest-path",
            "scripts/botcheck/Cargo.toml",
            "--no-default-features",
            "--features",
            "tools,audit",
            "--bin",
            "content-tools",
            "--",
            "release_version",
            "--check",
        ]],
        execution: None,
        min_files: 1,
        ok_detail: "version check and self-test passed",
        fixed_detail: true,
    },
    Gate {
        id: "test-guards",
        title: "Unit-suite policy: registered modules, reasons for skips, offline",
        owner: 2119,
        proves: "The offline suite stays hermetic and reviewable",
        evidence: &[],
        requires: &[],
        self_tests: &[&[
            "cargo",
            "run",
            "--locked",
            "--quiet",
            "--manifest-path",
            "scripts/botcheck/Cargo.toml",
            "--no-default-features",
            "--features",
            "tools",
            "--bin",
            "basic-tools",
            "--",
            "test-guards",
            "--self-test",
        ]],
        checks: &[&[
            "cargo",
            "run",
            "--locked",
            "--quiet",
            "--manifest-path",
            "scripts/botcheck/Cargo.toml",
            "--no-default-features",
            "--features",
            "tools",
            "--bin",
            "basic-tools",
            "--",
            "test-guards",
            "--check",
        ]],
        execution: None,
        min_files: 1,
        ok_detail: "offline suite guards passed",
        fixed_detail: true,
    },
    Gate {
        id: "app-contracts",
        title: "Every registry app declares its classification, smoke and API surface",
        owner: 2119,
        proves: "A shipped app is documented and an invented route fails the build",
        evidence: &[],
        requires: &[],
        self_tests: &[&[
            "cargo",
            "run",
            "--locked",
            "--quiet",
            "--manifest-path",
            "scripts/botcheck/Cargo.toml",
            "--no-default-features",
            "--features",
            "tools,audit",
            "--bin",
            "ops-tools",
            "--",
            "smoke_app_surfaces",
            "--self-test",
        ]],
        checks: &[&[
            "cargo",
            "run",
            "--locked",
            "--quiet",
            "--manifest-path",
            "scripts/botcheck/Cargo.toml",
            "--no-default-features",
            "--features",
            "tools,audit",
            "--bin",
            "ops-tools",
            "--",
            "smoke_app_surfaces",
            "--contracts",
        ]],
        execution: None,
        min_files: 1,
        ok_detail: "every registry app classified, smoked and documented",
        fixed_detail: true,
    },
    Gate {
        id: "flake-policy",
        title: "Flaky tests are registered, owned and inside the quarantine SLA",
        owner: 2119,
        proves: "A flake is time-boxed instead of retried until it passes",
        evidence: &[],
        requires: &[],
        self_tests: &[&[
            "cargo",
            "run",
            "--locked",
            "--quiet",
            "--manifest-path",
            "scripts/botcheck/Cargo.toml",
            "--no-default-features",
            "--features",
            "tools",
            "--bin",
            "quality-tools",
            "--",
            "flake_report",
            "--self-test",
        ]],
        checks: &[&[
            "cargo",
            "run",
            "--locked",
            "--quiet",
            "--manifest-path",
            "scripts/botcheck/Cargo.toml",
            "--no-default-features",
            "--features",
            "tools",
            "--bin",
            "quality-tools",
            "--",
            "flake_report",
            "--quarantine-only",
        ]],
        execution: None,
        min_files: 1,
        ok_detail: "no flake outside its SLA",
        fixed_detail: true,
    },
    Gate {
        id: "coverage-ratchet",
        title: "Coverage ratchet against a committed baseline",
        owner: 2119,
        proves: "A PR cannot lower the covered lines of the crate it touches",
        evidence: &[],
        requires: &["issues/coverage/baseline.json"],
        self_tests: &[&[
            "cargo",
            "run",
            "--locked",
            "--quiet",
            "--manifest-path",
            "scripts/botcheck/Cargo.toml",
            "--no-default-features",
            "--features",
            "tools",
            "--bin",
            "check-coverage",
            "--self-test",
        ]],
        checks: &[],
        execution: None,
        min_files: 1,
        ok_detail: "baseline committed; the ratchet self-test fails on a decrease",
        fixed_detail: true,
    },
    Gate {
        id: "product-profile",
        title: "Every app is classified always/preview/hidden and its feature compiles",
        owner: 2120,
        proves: "The supported surface is bounded and owned",
        evidence: &[],
        requires: &[],
        self_tests: &[&[
            "cargo",
            "run",
            "--locked",
            "--quiet",
            "--manifest-path",
            "scripts/botcheck/Cargo.toml",
            "--no-default-features",
            "--features",
            "tools",
            "--bin",
            "quality-tools",
            "--",
            "product_profile_check",
            "--self-test",
        ]],
        checks: &[
            &[
                "cargo",
                "run",
                "--locked",
                "--quiet",
                "--manifest-path",
                "scripts/botcheck/Cargo.toml",
                "--no-default-features",
                "--features",
                "tools",
                "--bin",
                "quality-tools",
                "--",
                "product_profile_check",
            ],
            &[
                "cargo",
                "run",
                "--locked",
                "--quiet",
                "--manifest-path",
                "scripts/botcheck/Cargo.toml",
                "--no-default-features",
                "--features",
                "tools",
                "--bin",
                "quality-tools",
                "--",
                "app_complexity_budget",
            ],
        ],
        execution: None,
        min_files: 1,
        ok_detail: "every app classified, owned and within the complexity budget",
        fixed_detail: true,
    },
    Gate {
        id: "security-scan",
        title: "Supply-chain and secret scans are wired in CI",
        owner: EPIC,
        proves: "cargo-deny, OSV, gitleaks, pip-audit, SBOM and actionlint still run",
        evidence: &[],
        requires: &[".gitleaks.toml", "deny.toml", "scripts/osv_allowlist.txt"],
        self_tests: &[],
        checks: &[],
        execution: None,
        min_files: 1,
        ok_detail: "security.yml wires 6 scans (gitleaks not installed here)",
        fixed_detail: true,
    },
    Gate {
        id: "adequacy-guard",
        title: "AGENTS.md structural rules stay at or below the baseline",
        owner: 1735,
        proves: "No new `unwrap`, `table!` outside botschema, 450+ line file or CDN asset",
        evidence: &[],
        requires: &[],
        self_tests: &[&[
            "cargo",
            "run",
            "--locked",
            "--quiet",
            "--manifest-path",
            "scripts/botcheck/Cargo.toml",
            "--no-default-features",
            "--features",
            "tools",
            "--bin",
            "quality-tools",
            "--",
            "adequacy_guard",
            "--self-test",
        ]],
        checks: &[&[
            "cargo",
            "run",
            "--locked",
            "--quiet",
            "--manifest-path",
            "scripts/botcheck/Cargo.toml",
            "--no-default-features",
            "--features",
            "tools",
            "--bin",
            "quality-tools",
            "--",
            "adequacy_guard",
            "--baseline",
            "issues/adequacy/baseline.json",
        ]],
        execution: None,
        min_files: 1,
        ok_detail: "adequacy rules at or below baseline",
        fixed_detail: true,
    },
    Gate {
        id: "i18n-lint",
        title: "Fluent catalogs and the keys the UI asks for are consistent",
        owner: 2090,
        proves: "A new user-facing string cannot ship untranslated or unbalanced",
        evidence: &[],
        requires: &[],
        self_tests: &[&[
            "cargo",
            "run",
            "--locked",
            "--quiet",
            "--manifest-path",
            "scripts/botcheck/Cargo.toml",
            "--no-default-features",
            "--features",
            "tools,audit",
            "--bin",
            "content-tools",
            "--",
            "i18n_lint",
            "--self-test",
        ]],
        checks: &[&[
            "cargo",
            "run",
            "--locked",
            "--quiet",
            "--manifest-path",
            "scripts/botcheck/Cargo.toml",
            "--no-default-features",
            "--features",
            "tools,audit",
            "--bin",
            "content-tools",
            "--",
            "i18n_lint",
            "--check",
        ]],
        execution: None,
        min_files: 1,
        ok_detail: "no new catalog violation",
        fixed_detail: true,
    },
    Gate {
        id: "workflow-pinning",
        title: "Every `uses:` is a commit SHA and no workflow trusts a fork",
        owner: 1726,
        proves: "A retargeted action tag cannot execute with the repository token",
        evidence: &[],
        requires: &[],
        self_tests: &[&[
            "cargo",
            "run",
            "--locked",
            "--quiet",
            "--manifest-path",
            "scripts/botcheck/Cargo.toml",
            "--no-default-features",
            "--features",
            "tools",
            "--bin",
            "check-workflow-pinning",
            "--",
            "--self-test",
        ]],
        checks: &[&[
            "cargo",
            "run",
            "--locked",
            "--quiet",
            "--manifest-path",
            "scripts/botcheck/Cargo.toml",
            "--no-default-features",
            "--features",
            "tools",
            "--bin",
            "check-workflow-pinning",
        ]],
        execution: None,
        min_files: 1,
        ok_detail: "every `uses:` is a commit SHA; no workflow trusts a fork",
        fixed_detail: true,
    },
];

const CHILDREN: &[(i32, &str, &[&str])] = &[
    (2112, "security(auth): JWT signature", &["security-auth"]),
    (2113, "security(webhooks): WhatsApp/Teams auth", &["security-webhooks"]),
    (
        2142,
        "security(webhooks): fail closed when the secret is unset",
        &["webhook-auth"],
    ),
    (2114, "security(mfa): TOTP encoding", &["security-mfa"]),
    (2115, "perf(slo): SLOs and budgets", &["slo-check"]),
    (2116, "ops(analytics): console, budgets, runbooks", &["ops-runbooks"]),
    (2117, "data(integrity): migrations, restore, tenancy", &["data-restore"]),
    (2118, "release(auto-bump): one version", &["release-version"]),
    (
        2119,
        "test(quality): ratchet, contracts, fuzzing",
        &["test-guards", "app-contracts", "coverage-ratchet", "flake-policy"],
    ),
    (2120, "product(focus): supported matrix", &["product-profile"]),
];

fn stable(text: &str) -> String {
    let first = match Regex::new(r"\s*\([^()]*\bscanned\b[^()]*\)") {
        Ok(re) => re.replace_all(text, "").to_string(),
        Err(_) => text.to_string(),
    };
    let second = match Regex::new(r"\s*\(?\bin in [\d.]+s\b\)?") {
        Ok(re) => re.replace_all(&first, "").to_string(),
        Err(_) => first,
    };
    second.trim().to_string()
}

fn last_line(text: &str) -> String {
    for line in text.lines().rev() {
        let trimmed = line.trim();
        if !trimmed.is_empty()
            && !trimmed.starts_with("- ")
            && !trimmed.starts_with("note:")
            && !trimmed.starts_with("remediation:")
            && !trimmed.starts_with("run: ")
        {
            return stable(trimmed);
        }
    }
    String::new()
}

fn sanitize(text: &str, root: &Path) -> String {
    let root_str = root.display().to_string();
    let with_slash = format!("{}/", root_str);
    text.replace(&with_slash, "")
        .replace(&root_str, ".")
        .trim()
        .to_string()
}

fn clip(text: &str, width: usize) -> String {
    let count = text.chars().count();
    if count <= width {
        return text.to_string();
    }
    let take = width.saturating_sub(1);
    let mut out: String = text.chars().take(take).collect();
    out.push('…');
    out
}

fn command_line(step: &[&str]) -> String {
    step.join(" ")
}

fn run_steps(
    gate: &'static Gate,
    steps: &'static [&'static [&'static str]],
    root: &Path,
) -> StageResult {
    let mut detail = gate.ok_detail.to_string();
    let mut first_fail: Option<String> = None;
    let mut first_gap: Option<String> = None;
    for step in steps {
        if step.is_empty() {
            continue;
        }
        let line = command_line(step);
        let mut command = Command::new(step[0]);
        command.args(&step[1..]).current_dir(root);
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                if first_gap.is_none() {
                    first_gap = Some(sanitize(
                        &format!("cannot run `{}`: {}", line, error),
                        root,
                    ));
                }
                continue;
            }
        };
        let started = Instant::now();
        let mut timed_out = false;
        let mut exit_status: Option<std::process::ExitStatus> = None;
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    exit_status = Some(status);
                    break;
                }
                Ok(None) => {
                    if started.elapsed() >= Duration::from_secs(TIMEOUT_SECS) {
                        timed_out = true;
                        let _ = child.kill();
                        let _ = child.wait();
                        break;
                    }
                    thread::sleep(Duration::from_millis(20));
                }
                Err(_) => break,
            }
        }
        if timed_out {
            if first_fail.is_none() {
                first_fail = Some(format!(
                    "`{}` timed out after {}s",
                    line, TIMEOUT_SECS
                ));
            }
            continue;
        }
        let mut stdout_bytes: Vec<u8> = Vec::new();
        let mut stderr_bytes: Vec<u8> = Vec::new();
        if let Some(mut out) = child.stdout.take() {
            let _ = out.read_to_end(&mut stdout_bytes);
        }
        if let Some(mut err) = child.stderr.take() {
            let _ = err.read_to_end(&mut stderr_bytes);
        }
        if exit_status.is_none() {
            if let Ok(status) = child.wait() {
                exit_status = Some(status);
            }
        }
        let code = exit_status.and_then(|status| status.code()).unwrap_or(1);
        if code != 0 {
            let stderr = String::from_utf8_lossy(&stderr_bytes).to_string();
            let stdout = String::from_utf8_lossy(&stdout_bytes).to_string();
            let reason = {
                let first = last_line(&stderr);
                if !first.is_empty() {
                    first
                } else {
                    let second = last_line(&stdout);
                    if !second.is_empty() {
                        second
                    } else {
                        "no output".to_string()
                    }
                }
            };
            if first_fail.is_none() {
                first_fail = Some(sanitize(
                    &format!("`{}` exited {}: {}", line, code, reason),
                    root,
                ));
            }
            continue;
        }
        if !gate.fixed_detail {
            let stdout = String::from_utf8_lossy(&stdout_bytes).to_string();
            let obs = last_line(&stdout);
            if !obs.is_empty() {
                detail = sanitize(&obs, root);
            }
        }
    }
    if let Some(failure) = first_fail {
        return StageResult::new(FAIL, failure);
    }
    if let Some(gap) = first_gap {
        return StageResult::new(GAP, gap);
    }
    if detail.is_empty() {
        detail = "passed".to_string();
    }
    StageResult::new(PASS, sanitize(&detail, root))
}

fn find_in_path(name: &str) -> bool {
    let path = match env::var_os("PATH") {
        Some(path) => path,
        None => return false,
    };
    for dir in env::split_paths(&path) {
        let candidate = dir.join(name);
        if let Ok(meta) = fs::metadata(&candidate) {
            if meta.is_file() {
                return true;
            }
        }
    }
    false
}

fn run_security_scan(gate: &'static Gate, root: &Path) -> ResultRow {
    let source = evaluate_source(gate, root);
    if source.status != PRESENT {
        let offline = StageResult::new(
            FAIL,
            format!("scan configuration missing: {}", source.detail),
        );
        return rebuild_row(
            gate,
            source,
            StageResult::not_required(),
            offline,
            StageResult::not_required(),
            String::new(),
            StageResult::not_required(),
        );
    }
    let workflow = match fs::read_to_string(root.join(".github/workflows/security.yml")) {
        Ok(text) => text,
        Err(error) => {
            let offline = StageResult::new(
                FAIL,
                format!("cannot read .github/workflows/security.yml: {}", error),
            );
            return rebuild_row(
                gate,
                source,
                StageResult::not_required(),
                offline,
                StageResult::not_required(),
                String::new(),
                StageResult::not_required(),
            );
        }
    };
    let absent: Vec<&str> = SECURITY_SCANS
        .iter()
        .filter(|scan| !workflow.contains(**scan))
        .copied()
        .collect();
    if !absent.is_empty() {
        let offline = StageResult::new(
            FAIL,
            format!("security.yml no longer wires: {}", absent.join(", ")),
        );
        return rebuild_row(
            gate,
            source,
            StageResult::not_required(),
            offline,
            StageResult::not_required(),
            String::new(),
            StageResult::not_required(),
        );
    }
    let offline = if find_in_path("gitleaks") {
        let result = run_steps(gate, GITLEAKS_STEP, root);
        if result.status == PASS {
            StageResult::new(
                PASS,
                format!(
                    "gitleaks executed locally; security.yml wires {} scans",
                    SECURITY_SCANS.len()
                ),
            )
        } else {
            result
        }
    } else {
        StageResult::new(
            GAP,
            format!(
                "workflow configuration present ({} scans); gitleaks not installed here, scan not executed locally",
                SECURITY_SCANS.len()
            ),
        )
    };
    rebuild_row(
        gate,
        source,
        StageResult::not_required(),
        offline,
        StageResult::not_required(),
        String::new(),
        StageResult::not_required(),
    )
}

fn run_gate(gate: &'static Gate, root: &Path, context: &ReceiptContext) -> ResultRow {
    if gate.id == "security-scan" {
        return run_security_scan(gate, root);
    }
    let runner = |g: &'static Gate,
                  steps: &'static [&'static [&'static str]],
                  r: &Path|
     -> StageResult { run_steps(g, steps, r) };
    evaluate_gate_with(gate, root, &runner, context)
}

fn current_commit(root: &Path) -> Option<String> {
    let dot = root.join(".git");
    let gitdir = if dot.is_dir() {
        dot
    } else if dot.is_file() {
        let text = fs::read_to_string(&dot).ok()?;
        let line = text.trim();
        let rest = line.strip_prefix("gitdir:")?.trim();
        let path = Path::new(rest);
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            root.join(path)
        }
    } else {
        return None;
    };
    let head_text = fs::read_to_string(gitdir.join("HEAD")).ok()?;
    let head = head_text.trim();
    if let Some(rest) = head.strip_prefix("ref:") {
        let ref_name = rest.trim();
        if let Ok(sha) = fs::read_to_string(gitdir.join(ref_name)) {
            let trimmed = sha.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
        if let Ok(packed) = fs::read_to_string(gitdir.join("packed-refs")) {
            for line in packed.lines() {
                let trimmed = line.trim();
                if trimmed.starts_with('#') || trimmed.is_empty() {
                    continue;
                }
                if let Some((sha, name)) = trimmed.split_once(' ') {
                    if name.trim() == ref_name && !sha.trim().is_empty() {
                        return Some(sha.trim().to_string());
                    }
                }
            }
        }
        None
    } else if head.len() >= 7 {
        Some(head.to_string())
    } else {
        None
    }
}

fn stage_json(stage: &StageResult) -> OJson {
    OJson::Object(vec![
        ("status".to_string(), OJson::Str(stage.status.to_string())),
        ("detail".to_string(), OJson::Str(stage.detail.clone())),
    ])
}

fn steps_json(steps: &'static [&'static [&'static str]]) -> Vec<OJson> {
    steps
        .iter()
        .map(|step| {
            OJson::Array(
                step.iter()
                    .map(|part| OJson::Str((*part).to_string()))
                    .collect(),
            )
        })
        .collect()
}

pub(crate) fn table_text(results: &[ResultRow]) -> String {
    let summary = summarize(results);
    let width = results
        .iter()
        .map(|r| r.gate.id.chars().count())
        .max()
        .unwrap_or(0);
    let plural = if results.len() == 1 { "" } else { "s" };
    let mut lines: Vec<String> = vec![
        format!(
            "PRODUCTION READINESS GATE (#{}) — {} check{}",
            EPIC,
            results.len(),
            plural
        ),
        String::new(),
        format!(
            "{:<7}  {:<width$}  {:<6}  DETAIL",
            "STATUS",
            "CHECK",
            "OWNER",
            width = width
        ),
        format!(
            "{}  {}  {}  {}",
            "-".repeat(7),
            "-".repeat(width),
            "-".repeat(6),
            "-".repeat(96)
        ),
    ];
    for result in results {
        let owner = format!("#{}", result.gate.owner);
        lines.push(format!(
            "{:<7}  {:<width$}  {:<6}  {}",
            result.status,
            result.gate.id,
            owner,
            clip(&result.detail, 116),
            width = width
        ));
    }
    lines.push(String::new());
    lines.push(format!(
        "{} check{}: {} PASS · {} PRESENT · {} GAP · {} FAIL",
        results.len(),
        plural,
        summary.pass,
        summary.present,
        summary.gap,
        summary.fail
    ));
    lines.push(format!(
        "Offline checks: {} ({} passed, {} failed, {} gap) · Required execution evidence: {} ({}/{})",
        if summary.offline_checks_passing {
            "PASSING"
        } else {
            "INCOMPLETE"
        },
        summary.offline_passed,
        summary.offline_failed,
        summary.offline_gap,
        if summary.execution_evidence_complete {
            "COMPLETE"
        } else {
            "INCOMPLETE"
        },
        summary.execution_verified,
        summary.execution_required
    ));
    if summary.fail > 0 {
        lines.push(
            "FAIL is a regression: fix it or land the gate — PRESENT and GAP are never a pass."
                .to_string(),
        );
    }
    lines.join("\n")
}

pub(crate) fn as_ordered_json(results: &[ResultRow], context: Option<&ReceiptContext>) -> OJson {
    let summary = summarize(results);
    let checks = results
        .iter()
        .map(|result| {
            let offline_ok = [&result.self_test, &result.offline_check]
                .iter()
                .all(|stage| stage.status == PASS || stage.status == NOT_REQUIRED);
            let execution_ok =
                result.execution.status == PASS || result.execution.status == NOT_REQUIRED;
            OJson::Object(vec![
                ("id".to_string(), OJson::Str(result.gate.id.to_string())),
                ("title".to_string(), OJson::Str(result.gate.title.to_string())),
                ("owner".to_string(), OJson::Int(result.gate.owner as i64)),
                ("proves".to_string(), OJson::Str(result.gate.proves.to_string())),
                ("status".to_string(), OJson::Str(result.status.to_string())),
                ("detail".to_string(), OJson::Str(result.detail.clone())),
                ("source".to_string(), stage_json(&result.source)),
                ("self_test".to_string(), stage_json(&result.self_test)),
                ("offline_check".to_string(), stage_json(&result.offline_check)),
                (
                    "execution".to_string(),
                    OJson::Object(vec![
                        ("status".to_string(), OJson::Str(result.execution.status.to_string())),
                        ("detail".to_string(), OJson::Str(result.execution.detail.clone())),
                        (
                            "required".to_string(),
                            OJson::Bool(result.gate.execution.is_some()),
                        ),
                        (
                            "evidence_class".to_string(),
                            OJson::Str(if result.execution_class.is_empty() {
                                "none".to_string()
                            } else {
                                result.execution_class.clone()
                            }),
                        ),
                    ]),
                ),
                (
                    "operator_exercise".to_string(),
                    OJson::Object(vec![
                        (
                            "status".to_string(),
                            OJson::Str(result.operator_exercise.status.to_string()),
                        ),
                        (
                            "detail".to_string(),
                            OJson::Str(result.operator_exercise.detail.clone()),
                        ),
                        (
                            "evidence_class".to_string(),
                            OJson::Str("operator-exercise".to_string()),
                        ),
                    ]),
                ),
                ("offline_checks_passing".to_string(), OJson::Bool(offline_ok)),
                (
                    "execution_evidence_complete".to_string(),
                    OJson::Bool(execution_ok),
                ),
            ])
        })
        .collect();
    let context_json = match context {
        Some(ctx) => OJson::Object(vec![
            (
                "commit".to_string(),
                match ctx.expected_commit.as_deref() {
                    Some(value) => OJson::Str(value.to_string()),
                    None => OJson::Null,
                },
            ),
            (
                "run_id".to_string(),
                match ctx.expected_run_id.as_deref() {
                    Some(value) => OJson::Str(value.to_string()),
                    None => OJson::Null,
                },
            ),
        ]),
        None => OJson::Null,
    };
    OJson::Object(vec![
        ("epic".to_string(), OJson::Int(EPIC as i64)),
        ("ok".to_string(), OJson::Bool(summary.fail == 0)),
        (
            "offline_checks_passing".to_string(),
            OJson::Bool(summary.offline_checks_passing),
        ),
        (
            "execution_evidence_complete".to_string(),
            OJson::Bool(summary.execution_evidence_complete),
        ),
        ("context".to_string(), context_json),
        (
            "summary".to_string(),
            OJson::Object(vec![
                ("total".to_string(), OJson::Int(results.len() as i64)),
                ("PASS".to_string(), OJson::Int(summary.pass as i64)),
                ("FAIL".to_string(), OJson::Int(summary.fail as i64)),
                ("GAP".to_string(), OJson::Int(summary.gap as i64)),
                ("PRESENT".to_string(), OJson::Int(summary.present as i64)),
                (
                    "offline_checks_passing".to_string(),
                    OJson::Bool(summary.offline_checks_passing),
                ),
                (
                    "offline_checks_passed".to_string(),
                    OJson::Bool(summary.offline_checks_passing),
                ),
                (
                    "offline_checks".to_string(),
                    OJson::Object(vec![
                        ("total".to_string(), OJson::Int(summary.offline_total as i64)),
                        ("passed".to_string(), OJson::Int(summary.offline_passed as i64)),
                        ("failed".to_string(), OJson::Int(summary.offline_failed as i64)),
                        ("gap".to_string(), OJson::Int(summary.offline_gap as i64)),
                    ]),
                ),
                (
                    "execution_evidence_complete".to_string(),
                    OJson::Bool(summary.execution_evidence_complete),
                ),
                (
                    "execution".to_string(),
                    OJson::Object(vec![
                        ("required".to_string(), OJson::Int(summary.execution_required as i64)),
                        ("verified".to_string(), OJson::Int(summary.execution_verified as i64)),
                        ("failed".to_string(), OJson::Int(summary.execution_failed as i64)),
                        ("gap".to_string(), OJson::Int(summary.execution_gap as i64)),
                    ]),
                ),
            ]),
        ),
        ("checks".to_string(), OJson::Array(checks)),
    ])
}

pub(crate) fn render_markdown(results: &[ResultRow]) -> String {
    let summary = summarize(results);
    let mut lines: Vec<String> = vec![
        "# Production Readiness Gate 🟡 IN PROGRESS".to_string(),
        String::new(),
        format!("<!-- Generated by `cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools,audit --bin ops-tools -- prod_readiness --markdown` (#{}). Do not edit by hand. -->", EPIC),
        String::new(),
        format!("The production-readiness program ([#{}](https://github.com/generalbots/generalbots/issues/{})) is only credible if its claims are executable. This page is generated by `ops-tools prod_readiness` from the same gate registry and evidence model as the CI table and JSON summary. Source matches are **PRESENT**, missing or unexecuted evidence is **GAP**, a failed check is **FAIL**, and **PASS** is only claimed at the level that actually ran.", EPIC, EPIC),
        String::new(),
        "Current-run execution receipts stay in the CI summary and JSON artifact; this committed page is deterministic and never embeds a run ID, timestamp or receipt content.".to_string(),
        String::new(),
        "| Status | Meaning |".to_string(),
        "|---|---|".to_string(),
        "| **PASS** | every required offline check or self-test ran and passed in this run (plus required execution evidence where a gate declares it) |".to_string(),
        "| **PRESENT** | required source files and markers exist — source presence alone is never a pass |".to_string(),
        "| **GAP** | required evidence is missing, unexecuted, unverified, or a CI receipt was ignored — not a pass |".to_string(),
        "| **FAIL** | an executed check or matching execution receipt failed — a regression; CI fails |".to_string(),
        String::new(),
        format!(
            "Committed page: **{} PASS · {} PRESENT · {} GAP · {} FAIL** of {} checks.",
            summary.pass,
            summary.present,
            summary.gap,
            summary.fail,
            results.len()
        ),
        String::new(),
        "## Workstreams".to_string(),
        String::new(),
        "| Issue | Workstream | Gate | Status |".to_string(),
        "|---|---|---|---|".to_string(),
    ];
    for (issue, title, gate_ids) in CHILDREN {
        let gates = gate_ids
            .iter()
            .map(|id| format!("`{}`", id))
            .collect::<Vec<_>>()
            .join(", ");
        let status = rollup_status(results, gate_ids);
        lines.push(format!(
            "| [#{}](https://github.com/generalbots/generalbots/issues/{}) | {} | {} | **{}** |",
            issue, issue, title, gates, status
        ));
    }
    lines.extend([
        String::new(),
        "## Checks".to_string(),
        String::new(),
        "| Check | Proves | Owner | Status | Source | Self-test | Offline check | Execution | Detail |".to_string(),
        "|---|---|---|---|---|---|---|---|---|".to_string(),
    ]);
    for result in results {
        let gate = result.gate;
        let detail = result.detail.replace('|', "\\|");
        lines.push(format!(
            "| `{}` | {} | [#{}](https://github.com/generalbots/generalbots/issues/{}) | **{}** | {} | {} | {} | {} | {} |",
            gate.id,
            gate.title,
            gate.owner,
            gate.owner,
            result.status,
            result.source.status,
            result.self_test.status,
            result.offline_check.status,
            result.execution.status,
            detail
        ));
    }
    lines.extend([
        String::new(),
        "## How to run it".to_string(),
        String::new(),
        "```bash".to_string(),
        "cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools,audit --bin ops-tools -- prod_readiness                  # table, exit 1 on FAIL".to_string(),
        "cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools,audit --bin ops-tools -- prod_readiness --json           # machine output".to_string(),
        "cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools,audit --bin ops-tools -- prod_readiness --markdown       # rewrite this page".to_string(),
        "cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools,audit --bin ops-tools -- prod_readiness --check-markdown # fail when this page drifts".to_string(),
        "cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools,audit --bin ops-tools -- prod_readiness --receipt /tmp/data-integrity-receipt.json --commit \"$GITHUB_SHA\" --run-id \"$GITHUB_RUN_ID\" --summary \"$GITHUB_STEP_SUMMARY\"".to_string(),
        "```".to_string(),
        String::new(),
        "CI runs it as the `prod-readiness` job in `.github/workflows/ci.yml`: any **FAIL** fails the build, and so does a page that no longer matches the gate output. Current-run receipts and the JSON summary are uploaded as the CI artifact instead of being committed here.".to_string(),
        String::new(),
        "A **GAP** row is the to-do list for the program: commit the source evidence, make the checker run, or supply the allowlisted execution receipt. Source presence is **PRESENT**, never **PASS**.".to_string(),
        String::new(),
        "The execution receipt schema and redacted samples live in `ops/production-readiness-receipt.schema.json`, `ops/production-readiness-receipt.example.json`, `ops/production-readiness-report-{pass,present,gap,fail}.example.json` and `ops/production-readiness-ci-run.example.md`.".to_string(),
        String::new(),
    ]);
    lines.join("\n")
}

fn append_summary(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    file.write_all(text.as_bytes())
        .map_err(|e| e.to_string())?;
    file.write_all(b"\n").map_err(|e| e.to_string())?;
    Ok(())
}

pub fn prod_readiness_main(raw_args: Vec<String>) -> i32 {
    let args = normalize_long_equals(raw_args);
    if args.iter().any(|arg| arg == "--self-test") {
        return crate::prod_tests::self_test();
    }
    let mut json = false;
    let mut markdown: Option<String> = None;
    let mut check_markdown: Option<String> = None;
    let mut only: Option<Vec<String>> = None;
    let mut receipts: Vec<String> = Vec::new();
    let mut summary_path: Option<String> = None;
    let mut root_override: Option<String> = None;
    let mut commit_arg: Option<String> = None;
    let mut run_arg: Option<String> = None;
    let mut require_execution = false;
    let mut i = 0usize;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--json" => json = true,
            "--require-execution" => require_execution = true,
            "--markdown" => {
                if let Some(next) = args.get(i + 1) {
                    if !next.starts_with('-') {
                        i += 1;
                        markdown = Some(next.clone());
                    } else {
                        markdown = Some(DOC.to_string());
                    }
                } else {
                    markdown = Some(DOC.to_string());
                }
            }
            "--check-markdown" => {
                if let Some(next) = args.get(i + 1) {
                    if !next.starts_with('-') {
                        i += 1;
                        check_markdown = Some(next.clone());
                    } else {
                        check_markdown = Some(DOC.to_string());
                    }
                } else {
                    check_markdown = Some(DOC.to_string());
                }
            }
            "--only" => match take_value(&args, &mut i, "--only") {
                Ok(value) => only.get_or_insert_with(Vec::new).push(value),
                Err(msg) => {
                    eprintln!("prod_readiness: error: {}", msg);
                    return 2;
                }
            },
            "--receipt" => match take_value(&args, &mut i, "--receipt") {
                Ok(value) => receipts.push(value),
                Err(msg) => {
                    eprintln!("prod_readiness: error: {}", msg);
                    return 2;
                }
            },
            "--summary" | "--ci-summary" => match take_value(&args, &mut i, arg) {
                Ok(value) => summary_path = Some(value),
                Err(msg) => {
                    eprintln!("prod_readiness: error: {}", msg);
                    return 2;
                }
            },
            "--root" => match take_value(&args, &mut i, "--root") {
                Ok(value) => root_override = Some(value),
                Err(msg) => {
                    eprintln!("prod_readiness: error: {}", msg);
                    return 2;
                }
            },
            "--commit" => match take_value(&args, &mut i, "--commit") {
                Ok(value) => commit_arg = Some(value),
                Err(msg) => {
                    eprintln!("prod_readiness: error: {}", msg);
                    return 2;
                }
            },
            "--run-id" => match take_value(&args, &mut i, "--run-id") {
                Ok(value) => run_arg = Some(value),
                Err(msg) => {
                    eprintln!("prod_readiness: error: {}", msg);
                    return 2;
                }
            },
            _ if arg.starts_with("--") => {
                eprintln!("prod_readiness: error: unrecognized arguments: {}", arg);
                return 2;
            }
            _ => {
                eprintln!("prod_readiness: error: unrecognized arguments: {}", arg);
                return 2;
            }
        }
        i += 1;
    }
    let root = match root_override {
        Some(value) => PathBuf::from(value),
        None => repo_root(),
    };
    let chosen: Vec<&'static Gate> = match &only {
        Some(ids) if !ids.is_empty() => GATES
            .iter()
            .filter(|gate| ids.iter().any(|id| id.as_str() == gate.id))
            .collect(),
        _ => GATES.iter().collect(),
    };
    if let Some(ids) = &only {
        let known: BTreeSet<&str> = GATES.iter().map(|g| g.id).collect();
        let mut unknown: Vec<String> = ids
            .iter()
            .filter(|id| !known.contains(id.as_str()))
            .cloned()
            .collect();
        unknown.sort();
        unknown.dedup();
        if !unknown.is_empty() {
            eprintln!("prod_readiness: unknown gate(s): {}", unknown.join(", "));
            return 1;
        }
    }
    let expected_commit = commit_arg
        .or_else(|| env::var("GITHUB_SHA").ok())
        .or_else(|| current_commit(&root));
    let expected_run_id = run_arg.or_else(|| env::var("GITHUB_RUN_ID").ok());
    let receipt_sources = load_receipt_files(&root, &receipts);
    let context = ReceiptContext::new(expected_commit, expected_run_id, receipt_sources);
    let results: Vec<ResultRow> = chosen
        .into_iter()
        .map(|gate| run_gate(gate, &root, &context))
        .collect();
    let summary = summarize(&results);
    if json {
        println!("{}", as_ordered_json(&results, Some(&context)).to_pretty());
    } else {
        println!("{}", table_text(&results));
    }
    if let Some(target) = summary_path {
        let path = if Path::new(&target).is_absolute() {
            PathBuf::from(&target)
        } else {
            root.join(&target)
        };
        if let Err(error) = append_summary(&path, &table_text(&results)) {
            eprintln!("prod_readiness: cannot write summary {}: {}", target, error);
            return 1;
        }
    }
    let code = exit_code(&summary, require_execution);
    if let Some(target) = markdown {
        let deterministic = deterministic_results(&results);
        let path = root.join(&target);
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Err(error) = fs::write(&path, render_markdown(&deterministic)) {
            eprintln!("prod_readiness: cannot write {}: {}", target, error);
            return 1;
        }
        println!("wrote {}", target);
    }
    if let Some(target) = check_markdown {
        let deterministic = deterministic_results(&results);
        let path = root.join(&target);
        if !path.is_file() {
            eprintln!("prod_readiness: {} is missing — run --markdown", target);
            return 3;
        }
        let expected = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(_) => String::new(),
        };
        if expected != render_markdown(&deterministic) {
            eprintln!(
                "prod_readiness: {} drifted from the gate output — run `ops-tools prod_readiness --markdown`",
                target
            );
            return 3;
        }
    }
    code
}

pub fn prod_readiness_gates_main(raw_args: Vec<String>) -> i32 {
    let args = normalize_long_equals(raw_args);
    if args.is_empty() {
        return 0;
    }
    if args.iter().any(|a| a == "--json") {
        let gates: Vec<OJson> = GATES
            .iter()
            .map(|g| {
                let mut combined: Vec<OJson> = steps_json(g.self_tests);
                combined.extend(steps_json(g.checks));
                let requires: Vec<OJson> = g
                    .requires
                    .iter()
                    .map(|s| OJson::Str((*s).to_string()))
                    .collect();
                let evidence: Vec<OJson> = g
                    .evidence
                    .iter()
                    .map(|(p, m)| {
                        OJson::Array(vec![OJson::Str((*p).to_string()), OJson::Str((*m).to_string())])
                    })
                    .collect();
                let execution = match g.execution {
                    Some(spec) => OJson::Object(vec![
                        ("kind".to_string(), OJson::Str("ci-job".to_string())),
                        ("job".to_string(), OJson::Str(spec.job.to_string())),
                        ("claim".to_string(), OJson::Str(spec.claim.to_string())),
                    ]),
                    None => OJson::Null,
                };
                OJson::Object(vec![
                    ("id".to_string(), OJson::Str(g.id.to_string())),
                    ("title".to_string(), OJson::Str(g.title.to_string())),
                    ("owner".to_string(), OJson::Int(g.owner as i64)),
                    ("proves".to_string(), OJson::Str(g.proves.to_string())),
                    ("steps".to_string(), OJson::Array(combined)),
                    ("self_tests".to_string(), OJson::Array(steps_json(g.self_tests))),
                    ("checks".to_string(), OJson::Array(steps_json(g.checks))),
                    ("requires".to_string(), OJson::Array(requires)),
                    ("evidence".to_string(), OJson::Array(evidence)),
                    ("execution".to_string(), execution),
                    ("min_files".to_string(), OJson::Int(g.min_files as i64)),
                    ("ok_detail".to_string(), OJson::Str(g.ok_detail.to_string())),
                    ("fixed_detail".to_string(), OJson::Bool(g.fixed_detail)),
                ])
            })
            .collect();
        let children: Vec<OJson> = CHILDREN
            .iter()
            .map(|(issue, title, ids)| {
                OJson::Object(vec![
                    ("issue".to_string(), OJson::Int(*issue as i64)),
                    ("title".to_string(), OJson::Str(title.to_string())),
                    (
                        "gates".to_string(),
                        OJson::Array(ids.iter().map(|s| OJson::Str((*s).to_string())).collect()),
                    ),
                ])
            })
            .collect();
        let payload = OJson::Object(vec![
            ("epic".to_string(), OJson::Int(EPIC as i64)),
            ("gates".to_string(), OJson::Array(gates)),
            ("children".to_string(), OJson::Array(children)),
        ]);
        println!("{}", payload.to_pretty());
        return 0;
    }
    eprintln!(
        "prod_readiness_gates: unrecognized arguments: {}",
        args.join(" ")
    );
    2
}

fn parse_count(value: &str) -> Result<i64, String> {
    match value.trim().parse::<i64>() {
        Ok(number) if number >= 0 => Ok(number),
        _ => Err(format!("invalid count `{value}`")),
    }
}

fn result_arg(value: &str) -> Result<&'static str, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "pass" => Ok("pass"),
        "fail" => Ok("fail"),
        "skipped" => Ok("skipped"),
        "cancelled" => Ok("cancelled"),
        _ => Err(format!("invalid result `{value}`")),
    }
}

pub fn prod_readiness_receipt_main(raw_args: Vec<String>) -> i32 {
    let args = normalize_long_equals(raw_args);
    let mut output: Option<String> = None;
    let mut evidence_class = "ci-job".to_string();
    let mut commit: Option<String> = None;
    let mut run_id: Option<String> = None;
    let mut job_conclusion = "success".to_string();
    let mut migrations = "pass".to_string();
    let mut restore = "pass".to_string();
    let mut tenancy = "pass".to_string();
    let mut count_migrations = "0".to_string();
    let mut count_tables = "0".to_string();
    let mut count_rows = "0".to_string();
    let mut count_tenant_probes = "0".to_string();
    let mut operator: Option<String> = None;
    let mut quarter: Option<String> = None;
    let mut completed_at: Option<String> = None;
    let mut evidence_ref: Option<String> = None;
    let mut i = 0usize;
    macro_rules! receipt_arg {
        ($flag:expr) => {
            match take_value(&args, &mut i, $flag) {
                Ok(value) => value,
                Err(error) => {
                    eprintln!("prod_readiness_receipt: {}", error);
                    return 2;
                }
            }
        };
    }
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--output" => output = Some(receipt_arg!(arg)),
            "--evidence-class" => evidence_class = receipt_arg!(arg),
            "--commit" => commit = Some(receipt_arg!(arg)),
            "--run-id" => run_id = Some(receipt_arg!(arg)),
            "--job-conclusion" => job_conclusion = receipt_arg!(arg),
            "--migrations" => migrations = receipt_arg!(arg),
            "--restore" => restore = receipt_arg!(arg),
            "--tenancy" => tenancy = receipt_arg!(arg),
            "--count-migrations" => count_migrations = receipt_arg!(arg),
            "--count-tables" => count_tables = receipt_arg!(arg),
            "--count-rows" => count_rows = receipt_arg!(arg),
            "--count-tenant-probes" => count_tenant_probes = receipt_arg!(arg),
            "--operator" => operator = Some(receipt_arg!(arg)),
            "--quarter" => quarter = Some(receipt_arg!(arg)),
            "--completed-at" => completed_at = Some(receipt_arg!(arg)),
            "--evidence-ref" => evidence_ref = Some(receipt_arg!(arg)),
            other => {
                eprintln!("prod_readiness_receipt: unrecognized argument `{}`", other);
                return 2;
            }
        }
        i += 1;
    }
    let output = match output {
        Some(path) => path,
        None => {
            eprintln!("prod_readiness_receipt: --output is required");
            return 2;
        }
    };
    let commit = match commit {
        Some(value) if !value.trim().is_empty() => value,
        _ => {
            eprintln!("prod_readiness_receipt: --commit is required");
            return 2;
        }
    };
    let parse_result = |value: &str| -> Result<String, String> {
        result_arg(value).map(|r| r.to_string())
    };
    let migration_result = match parse_result(&migrations) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("prod_readiness_receipt: {}", error);
            return 2;
        }
    };
    let restore_result = match parse_result(&restore) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("prod_readiness_receipt: {}", error);
            return 2;
        }
    };
    let tenancy_result = match parse_result(&tenancy) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("prod_readiness_receipt: {}", error);
            return 2;
        }
    };
    let counts = [
        ("migrations", parse_count(&count_migrations)),
        ("tables", parse_count(&count_tables)),
        ("rows", parse_count(&count_rows)),
        ("tenant_probes", parse_count(&count_tenant_probes)),
    ];
    let mut count_values: Vec<i64> = Vec::new();
    for (name, parsed) in counts {
        match parsed {
            Ok(value) => count_values.push(value),
            Err(error) => {
                eprintln!("prod_readiness_receipt: {} for `{}`", error, name);
                return 2;
            }
        }
    }
    let conclusion = job_conclusion.trim().to_ascii_lowercase();
    let (payload, pretty) = if evidence_class == "operator-exercise" {
        let operator = match operator {
            Some(value) => value,
            None => {
                eprintln!("prod_readiness_receipt: --operator is required for operator-exercise");
                return 2;
            }
        };
        let quarter = match quarter {
            Some(value) => value,
            None => {
                eprintln!("prod_readiness_receipt: --quarter is required for operator-exercise");
                return 2;
            }
        };
        let completed_at = match completed_at {
            Some(value) => value,
            None => {
                eprintln!("prod_readiness_receipt: --completed-at is required for operator-exercise");
                return 2;
            }
        };
        let evidence_ref = match evidence_ref {
            Some(value) => value,
            None => {
                eprintln!("prod_readiness_receipt: --evidence-ref is required for operator-exercise");
                return 2;
            }
        };
        if !(evidence_ref.starts_with("restricted:") || evidence_ref.starts_with("private:")) {
            eprintln!("prod_readiness_receipt: --evidence-ref must start with restricted: or private:");
            return 2;
        }
        let payload = OJson::Object(vec![
            ("schema".to_string(), OJson::Str("production-readiness-receipt/1".to_string())),
            ("evidence_class".to_string(), OJson::Str("operator-exercise".to_string())),
            ("job".to_string(), OJson::Str("operator-quarterly-exercise".to_string())),
            ("commit".to_string(), OJson::Str(commit)),
            ("quarter".to_string(), OJson::Str(quarter)),
            ("operator".to_string(), OJson::Str(operator)),
            ("completed_at".to_string(), OJson::Str(completed_at)),
            ("evidence_ref".to_string(), OJson::Str(evidence_ref)),
            (
                "counts".to_string(),
                OJson::Object(vec![
                    ("migrations".to_string(), OJson::Int(count_values[0])),
                    ("tables".to_string(), OJson::Int(count_values[1])),
                    ("rows".to_string(), OJson::Int(count_values[2])),
                    ("tenant_probes".to_string(), OJson::Int(count_values[3])),
                ]),
            ),
            (
                "results".to_string(),
                OJson::Object(vec![
                    ("migration".to_string(), OJson::Str(migration_result)),
                    ("restore".to_string(), OJson::Str(restore_result)),
                    ("tenancy".to_string(), OJson::Str(tenancy_result)),
                ]),
            ),
        ]);
        (payload, "operator")
    } else if evidence_class == "ci-job" {
        let run_id = match run_id {
            Some(value) if !value.trim().is_empty() => value,
            _ => {
                eprintln!("prod_readiness_receipt: --run-id is required for ci-job");
                return 2;
            }
        };
        if !["success", "failure", "cancelled", "skipped"].contains(&conclusion.as_str()) {
            eprintln!("prod_readiness_receipt: invalid --job-conclusion `{}`", job_conclusion);
            return 2;
        }
        let payload = OJson::Object(vec![
            ("schema".to_string(), OJson::Str("production-readiness-receipt/1".to_string())),
            ("evidence_class".to_string(), OJson::Str("ci-job".to_string())),
            ("job".to_string(), OJson::Str("data-integrity".to_string())),
            ("commit".to_string(), OJson::Str(commit)),
            ("run_id".to_string(), OJson::Str(run_id)),
            ("job_conclusion".to_string(), OJson::Str(conclusion)),
            (
                "counts".to_string(),
                OJson::Object(vec![
                    ("migrations".to_string(), OJson::Int(count_values[0])),
                    ("tables".to_string(), OJson::Int(count_values[1])),
                    ("rows".to_string(), OJson::Int(count_values[2])),
                    ("tenant_probes".to_string(), OJson::Int(count_values[3])),
                ]),
            ),
            (
                "results".to_string(),
                OJson::Object(vec![
                    ("migration".to_string(), OJson::Str(migration_result)),
                    ("restore".to_string(), OJson::Str(restore_result)),
                    ("tenancy".to_string(), OJson::Str(tenancy_result)),
                ]),
            ),
        ]);
        (payload, "ci")
    } else {
        eprintln!(
            "prod_readiness_receipt: invalid --evidence-class `{}`",
            evidence_class
        );
        return 2;
    };
    let path = PathBuf::from(&output);
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            if let Err(error) = fs::create_dir_all(parent) {
                eprintln!("prod_readiness_receipt: {}", error);
                return 1;
            }
        }
    }
    let text = format!("{}\n", payload.to_pretty());
    if let Err(error) = fs::write(&path, text) {
        eprintln!("prod_readiness_receipt: cannot write {}: {}", output, error);
        return 1;
    }
    println!(
        "wrote {} production-readiness receipt ({})",
        output, pretty
    );
    0
}
