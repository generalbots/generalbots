use super::util::{
    normalize_long_equals, repo_root, take_value, OJson,
};
use regex::Regex;
use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const EPIC: i32 = 2121;
const PASS: &str = "PASS";
const FAIL: &str = "FAIL";
const SKIP: &str = "SKIP";
const SECURITY_SCANS: [&str; 6] = [
    "cargo-deny",
    "osv-scanner",
    "gitleaks",
    "pip-audit",
    "syft",
    "actionlint",
];

struct Gate {
    id: &'static str,
    title: &'static str,
    owner: i32,
    proves: &'static str,
    steps: &'static [&'static [&'static str]],
    requires: &'static [&'static str],
    evidence: &'static [(&'static str, &'static str)],
    min_files: usize,
    ok_detail: &'static str,
    fixed_detail: bool,
}

const GATES: &[Gate] = &[
    Gate {
        id: "security-auth",
        title: "JWT claims are signature-verified before they pick a tenant",
        owner: 2112,
        proves: "A forged/`alg=none` token cannot select another tenant's branch",
        steps: &[],
        requires: &[],
        evidence: &[("botserver/crates/botsecurity-core/src/scope.rs", "fn a_forged_signature_cannot_select_a_branch")],
        min_files: 1,
        ok_detail: "regression test present (executed by the unit-tests job)",
        fixed_detail: false,
    },
    Gate {
        id: "security-webhooks",
        title: "WhatsApp/Teams inbound requests prove their origin",
        owner: 2113,
        proves: "An unauthenticated POST cannot create a bot turn",
        steps: &[],
        requires: &[],
        evidence: &[
            ("botserver/crates/botwhatsapp/src/utils_tests.rs", "fn a_published_vector_verifies"),
            ("botserver/crates/botmsteams/src/auth/tests.rs", "async fn a_tampered_body_is_rejected"),
        ],
        min_files: 1,
        ok_detail: "regression tests present (executed by the unit-tests job)",
        fixed_detail: false,
    },
    Gate {
        id: "webhook-auth",
        title: "Every inbound channel webhook fails closed when its secret is unset",
        owner: 2142,
        proves: "An unset or wrong secret refuses the delivery; no channel accepts unsigned POSTs",
        steps: &[
            &["python3", "scripts/check_webhook_auth.py", "--self-test"],
            &["python3", "scripts/check_webhook_auth.py"],
        ],
        requires: &[],
        evidence: &[
            ("botserver/crates/bottelegram/src/webhook_gate_tests.rs", "fn an_unconfigured_secret_fails_closed"),
            ("botserver/crates/botinstagram/src/auth_tests.rs", "fn an_unconfigured_app_secret_fails_closed"),
        ],
        min_files: 1,
        ok_detail: "every inbound route verified (or allowlisted); unset secrets refuse deliveries",
        fixed_detail: true,
    },
    Gate {
        id: "security-mfa",
        title: "TOTP enrollment and verification share one secret encoding",
        owner: 2114,
        proves: "A code from the QR secret is accepted by the server",
        steps: &[],
        requires: &[],
        evidence: &[("botserver/crates/botsecurity-auth/src/mfa/totp_tests.rs", "fn a_code_from_the_qr_secret_verifies_on_the_server")],
        min_files: 1,
        ok_detail: "regression test present (executed by the unit-tests job)",
        fixed_detail: false,
    },
    Gate {
        id: "slo-check",
        title: "SLOs are defined, instrumented and gated",
        owner: 2115,
        proves: "A latency/error/cost regression fails instead of shipping silently",
        steps: &[
            &["python3", "scripts/check_slo.py", "--self-test"],
            &["python3", "scripts/check_slo.py", "--snapshot", "perf/baselines/local-mock.json"],
        ],
        requires: &["ops/slo.yaml", "perf/baselines/local-mock.json"],
        evidence: &[],
        min_files: 1,
        ok_detail: "",
        fixed_detail: false,
    },
    Gate {
        id: "ops-runbooks",
        title: "Operational runbooks exist for the on-call surface",
        owner: 2116,
        proves: "Analytics console, error budgets and runbooks are operable, not prose",
        steps: &[],
        requires: &[],
        evidence: &[("botbook/src/admin/deploy/operations/runbook-*.md", "")],
        min_files: 6,
        ok_detail: "six runbooks published",
        fixed_detail: false,
    },
    Gate {
        id: "data-restore",
        title: "Restore drill proves migrations, tenancy and recovery together",
        owner: 2117,
        proves: "A production-like restore boots, stays tenant-isolated and the exercise evaluator fails closed",
        steps: &[&["python3", "scripts/recovery_exercise.py", "--self-test"]],
        requires: &[],
        evidence: &[
            ("bottest/tests/integration/data_integrity/restore.rs", ""),
            ("bottest/tests/integration/data_integrity/isolation.rs", ""),
            ("scripts/restore_drill.sh", "gb_restore_drill_"),
            ("scripts/restore_drill_checks.py", "cross-tenant"),
            ("scripts/recovery_exercise.py", "manifest only"),
        ],
        min_files: 1,
        ok_detail: "pg_dump/pg_restore drill + RTO/RPO exercise evaluator (data-integrity job)",
        fixed_detail: false,
    },
    Gate {
        id: "release-version",
        title: "One version everywhere, and the tag is applied to the build",
        owner: 2118,
        proves: "A tag and `/api/product.version` cannot disagree",
        steps: &[
            &["python3", "scripts/release_version.py", "--check"],
            &["python3", "scripts/release_version.py", "selftest"],
        ],
        requires: &[],
        evidence: &[],
        min_files: 1,
        ok_detail: "",
        fixed_detail: false,
    },
    Gate {
        id: "test-guards",
        title: "Unit-suite policy: registered modules, reasons for skips, offline",
        owner: 2119,
        proves: "The offline suite stays hermetic and reviewable",
        steps: &[
            &["python3", "scripts/test_guards.py", "--check"],
            &["python3", "scripts/test_guards.py", "--self-test"],
        ],
        requires: &[],
        evidence: &[],
        min_files: 1,
        ok_detail: "",
        fixed_detail: false,
    },
    Gate {
        id: "app-contracts",
        title: "Every registry app declares its classification, smoke and API surface",
        owner: 2119,
        proves: "A shipped app is documented and an invented route fails the build",
        steps: &[&["python3", "scripts/smoke_app_surfaces.py", "--contracts"]],
        requires: &[],
        evidence: &[],
        min_files: 1,
        ok_detail: "every registry app classified, smoked and documented",
        fixed_detail: true,
    },
    Gate {
        id: "flake-policy",
        title: "Flaky tests are registered, owned and inside the quarantine SLA",
        owner: 2119,
        proves: "A flake is time-boxed instead of retried until it passes",
        steps: &[
            &["python3", "scripts/flake_report.py", "--self-test"],
            &["python3", "scripts/flake_report.py", "--quarantine-only"],
        ],
        requires: &[],
        evidence: &[],
        min_files: 1,
        ok_detail: "no flake outside its SLA",
        fixed_detail: true,
    },
    Gate {
        id: "coverage-ratchet",
        title: "Coverage ratchet against a committed baseline",
        owner: 2119,
        proves: "A PR cannot lower the covered lines of the crate it touches",
        steps: &[&["python3", "scripts/check_coverage.py", "--self-test"]],
        requires: &["issues/coverage/baseline.json"],
        evidence: &[],
        min_files: 1,
        ok_detail: "baseline committed; the ratchet self-test fails on a decrease",
        fixed_detail: true,
    },
    Gate {
        id: "product-profile",
        title: "Every app is classified always/preview/hidden and its feature compiles",
        owner: 2120,
        proves: "The supported surface is bounded and owned",
        steps: &[
            &["python3", "scripts/product_profile_check.py", "--self-test"],
            &["python3", "scripts/product_profile_check.py"],
            &["python3", "scripts/app_complexity_budget.py"],
        ],
        requires: &[],
        evidence: &[],
        min_files: 1,
        ok_detail: "every app classified, owned and within the complexity budget",
        fixed_detail: true,
    },
    Gate {
        id: "security-scan",
        title: "Supply-chain and secret scans are wired in CI",
        owner: EPIC,
        proves: "cargo-deny, OSV, gitleaks, pip-audit, SBOM and actionlint still run",
        steps: &[],
        requires: &[".gitleaks.toml", "deny.toml", "scripts/osv_allowlist.txt"],
        evidence: &[],
        min_files: 1,
        ok_detail: "",
        fixed_detail: false,
    },
    Gate {
        id: "adequacy-guard",
        title: "AGENTS.md structural rules stay at or below the baseline",
        owner: 1735,
        proves: "No new `unwrap`, `table!` outside botschema, 450+ line file or CDN asset",
        steps: &[
            &["python3", "scripts/adequacy_guard.py", "--self-test"],
            &["python3", "scripts/adequacy_guard.py", "--baseline", "issues/adequacy/baseline.json"],
        ],
        requires: &[],
        evidence: &[],
        min_files: 1,
        ok_detail: "",
        fixed_detail: false,
    },
    Gate {
        id: "i18n-lint",
        title: "Fluent catalogs and the keys the UI asks for are consistent",
        owner: 2090,
        proves: "A new user-facing string cannot ship untranslated or unbalanced",
        steps: &[
            &["python3", "scripts/i18n_lint.py", "--self-test"],
            &["python3", "scripts/i18n_lint.py", "--check"],
        ],
        requires: &[],
        evidence: &[],
        min_files: 1,
        ok_detail: "no new catalog violation",
        fixed_detail: true,
    },
    Gate {
        id: "workflow-pinning",
        title: "Every `uses:` is a commit SHA and no workflow trusts a fork",
        owner: 1726,
        proves: "A retargeted action tag cannot execute with the repository token",
        steps: &[
            &["python3", "scripts/check_workflow_pinning.py", "--self-test"],
            &["python3", "scripts/check_workflow_pinning.py"],
        ],
        requires: &[],
        evidence: &[],
        min_files: 1,
        ok_detail: "every `uses:` is a commit SHA; no workflow trusts a fork",
        fixed_detail: true,
    },
];

const CHILDREN: &[(i32, &str, &[&str])] = &[
    (2112, "security(auth): JWT signature", &["security-auth"]),
    (2113, "security(webhooks): WhatsApp/Teams auth", &["security-webhooks"]),
    (2142, "security(webhooks): fail closed when the secret is unset", &["webhook-auth"]),
    (2114, "security(mfa): TOTP encoding", &["security-mfa"]),
    (2115, "perf(slo): SLOs and budgets", &["slo-check"]),
    (2116, "ops(analytics): console, budgets, runbooks", &["ops-runbooks"]),
    (2117, "data(integrity): migrations, restore, tenancy", &["data-restore"]),
    (2118, "release(auto-bump): one version", &["release-version"]),
    (2119, "test(quality): ratchet, contracts, fuzzing", &["test-guards", "app-contracts", "coverage-ratchet", "flake-policy"]),
    (2120, "product(focus): supported matrix", &["product-profile"]),
];

const DOC: &str = "botbook/src/admin/deploy/production-readiness.md";
const TIMEOUT_SECS: u64 = 300;

struct ResultRow {
    gate: &'static Gate,
    status: &'static str,
    detail: String,
}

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
            let matched = pc == '?' || pc == nc;
            let val = if pc == '*' {
                dp.get(i - 1).and_then(|r| r.get(j)).copied().unwrap_or(false)
                    || dp.get(i).and_then(|r| r.get(j - 1)).copied().unwrap_or(false)
            } else {
                matched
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

fn glob_paths(root: &Path, pattern: &str) -> Vec<PathBuf> {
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

fn command_line(step: &[&str]) -> String {
    step.join(" ")
}

fn run_commands(gate: &Gate, steps: &[&[&str]], root: &Path) -> ResultRow {
    let mut detail = gate.ok_detail.to_string();
    for step in steps {
        let line = command_line(step);
        if step.is_empty() {
            continue;
        }
        let program = if step[0] == "python3" {
            "python3"
        } else {
            step[0]
        };
        let mut command = Command::new(program);
        command.args(&step[1..]).current_dir(root);
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                return ResultRow {
                    gate,
                    status: SKIP,
                    detail: format!("cannot run `{}`: {}", line, error),
                }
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
            return ResultRow {
                gate,
                status: FAIL,
                detail: format!("`{}` timed out after {}s", line, TIMEOUT_SECS),
            };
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
        let code = exit_status
            .and_then(|status| status.code())
            .unwrap_or(1);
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
            return ResultRow {
                gate,
                status: FAIL,
                detail: sanitize(&format!("`{}` exited {}: {}", line, code, reason), root),
            };
        }
        if !gate.fixed_detail {
            let stdout = String::from_utf8_lossy(&stdout_bytes).to_string();
            let obs = last_line(&stdout);
            if !obs.is_empty() {
                detail = obs;
            }
        }
    }
    ResultRow {
        gate,
        status: PASS,
        detail,
    }
}

fn check_evidence(gate: &Gate, root: &Path) -> ResultRow {
    let mut matched: Vec<PathBuf> = Vec::new();
    let mut missing: Vec<String> = Vec::new();
    for (pattern, marker) in gate.evidence {
        let mut hits = glob_paths(root, *pattern);
        if !marker.is_empty() {
            hits.retain(|path| {
                fs::read_to_string(path)
                    .map(|text| text.contains(*marker))
                    .unwrap_or(false)
            });
        }
        if hits.len() < gate.min_files {
            let mut text = pattern.to_string();
            if !marker.is_empty() {
                text.push_str(&format!(" containing `{}`", marker));
            }
            missing.push(text);
        } else {
            matched.extend(hits);
        }
    }
    if !missing.is_empty() {
        let joined = missing.join(" and ");
        return ResultRow {
            gate,
            status: SKIP,
            detail: sanitize(
                &format!("not landed yet — expected {}× {}", gate.min_files, joined),
                root,
            ),
        };
    }
    let names = matched
        .iter()
        .take(2)
        .map(|path| {
            path.strip_prefix(root)
                .unwrap_or(path)
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect::<Vec<_>>()
        .join(", ");
    let more = if matched.len() > 2 {
        format!(" (+{})", matched.len() - 2)
    } else {
        String::new()
    };
    let detail = if gate.ok_detail.is_empty() {
        format!("{}{}", names, more)
    } else {
        gate.ok_detail.to_string()
    };
    ResultRow {
        gate,
        status: PASS,
        detail,
    }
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

fn check_security_scan(gate: &Gate, root: &Path) -> ResultRow {
    let missing: Vec<String> = gate
        .requires
        .iter()
        .filter(|name| !root.join(name).is_file())
        .map(|name| name.to_string())
        .collect();
    if !missing.is_empty() {
        return ResultRow {
            gate,
            status: FAIL,
            detail: format!("scan configuration missing: {}", missing.join(", ")),
        };
    }
    if find_in_path("gitleaks") {
        let steps: &[&[&str]] = &[&[
            "gitleaks",
            "detect",
            "--no-git",
            "--no-banner",
            "--redact",
        ]];
        return run_commands(gate, steps, root);
    }
    let workflow = match fs::read_to_string(root.join(".github/workflows/security.yml")) {
        Ok(text) => text,
        Err(error) => {
            return ResultRow {
                gate,
                status: FAIL,
                detail: format!("cannot read .github/workflows/security.yml: {}", error),
            }
        }
    };
    let absent: Vec<&str> = SECURITY_SCANS
        .iter()
        .filter(|scan| !workflow.contains(**scan))
        .copied()
        .collect();
    if !absent.is_empty() {
        return ResultRow {
            gate,
            status: FAIL,
            detail: format!("security.yml no longer wires: {}", absent.join(", ")),
        };
    }
    ResultRow {
        gate,
        status: PASS,
        detail: format!(
            "security.yml wires {} scans (gitleaks not installed here)",
            SECURITY_SCANS.len()
        ),
    }
}

fn run_gate(gate: &Gate, root: &Path) -> ResultRow {
    if gate.id == "security-scan" {
        return check_security_scan(gate, root);
    }
    if !gate.steps.is_empty() {
        let mut needed: Vec<String> = gate.requires.iter().map(|s| s.to_string()).collect();
        for step in gate.steps {
            if step.len() > 1 && step[0] == "python3" && step[1].ends_with(".py") {
                needed.push(step[1].to_string());
            }
        }
        let missing: Vec<String> = needed
            .into_iter()
            .filter(|name| !root.join(name).exists())
            .collect();
        if !missing.is_empty() {
            return ResultRow {
                gate,
                status: SKIP,
                detail: format!("not landed yet — expected {}", missing.join(", ")),
            };
        }
        return run_commands(gate, gate.steps, root);
    }
    check_evidence(gate, root)
}

fn tally(results: &[ResultRow]) -> (usize, usize, usize) {
    let mut pass = 0;
    let mut fail = 0;
    let mut skip = 0;
    for result in results {
        match result.status {
            PASS => pass += 1,
            FAIL => fail += 1,
            _ => skip += 1,
        }
    }
    (pass, fail, skip)
}

fn print_table(results: &[ResultRow]) {
    let (pass, fail, skip) = tally(results);
    let width = results
        .iter()
        .map(|r| r.gate.id.chars().count())
        .max()
        .unwrap_or(0);
    let plural = if results.len() == 1 { "" } else { "s" };
    println!(
        "PRODUCTION READINESS GATE (#{}) — {} check{}",
        EPIC,
        results.len(),
        plural
    );
    println!();
    println!(
        "{:<6}  {:<width$}  {:<6}  DETAIL",
        "STATUS",
        "CHECK",
        "OWNER",
        width = width
    );
    println!(
        "{}  {}  {}  {}",
        "-".repeat(6),
        "-".repeat(width),
        "-".repeat(6),
        "-".repeat(78)
    );
    for result in results {
        let owner = format!("#{}", result.gate.owner);
        println!(
            "{:<6}  {:<width$}  {:<6}  {}",
            result.status,
            result.gate.id,
            owner,
            clip(&result.detail, 78),
            width = width
        );
    }
    println!();
    println!(
        "{} check{}: {} PASS · {} FAIL · {} SKIP",
        results.len(),
        plural,
        pass,
        fail,
        skip
    );
    if fail > 0 {
        println!("FAIL is a regression: fix it or land the gate — SKIP is never a pass.");
    }
}

fn child_status(results: &[ResultRow], gate_ids: &[&str]) -> &'static str {
    let statuses: Vec<&str> = results
        .iter()
        .filter(|r| gate_ids.contains(&r.gate.id))
        .map(|r| r.status)
        .collect();
    if statuses.is_empty() {
        return SKIP;
    }
    if statuses.contains(&FAIL) {
        return FAIL;
    }
    if statuses.contains(&SKIP) {
        SKIP
    } else {
        PASS
    }
}

fn render_markdown(results: &[ResultRow]) -> String {
    let (pass, fail, skip) = tally(results);
    let mut lines: Vec<String> = vec![
        "# Production Readiness Gate 🟡 IN PROGRESS".to_string(),
        String::new(),
        format!("<!-- Generated by `python3 scripts/prod_readiness.py --markdown` (#{}). Do not edit by hand. -->", EPIC),
        String::new(),
        format!(
            "The production-readiness program [#{}](https://github.com/generalbots/generalbots/issues/{}) is only credible if its claims are executable. This page is generated from `scripts/prod_readiness.py`, the single gate that runs every readiness check the repository owns and reports one row per check with the issue that owns it.",
            EPIC, EPIC
        ),
        String::new(),
        "| Status | Meaning |".to_string(),
        "|---|---|".to_string(),
        "| **PASS** | the check ran and passed |".to_string(),
        "| **FAIL** | the check ran and failed — a regression; CI fails |".to_string(),
        "| **SKIP** | the gate does not exist yet — the row names the issue and what must land |".to_string(),
        String::new(),
        format!(
            "Current run: **{} PASS · {} FAIL · {} SKIP** of {} checks.",
            pass,
            fail,
            skip,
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
        let status = child_status(results, gate_ids);
        lines.push(format!(
            "| [#{}](https://github.com/generalbots/generalbots/issues/{}) | {} | {} | **{}** |",
            issue, issue, title, gates, status
        ));
    }
    lines.extend([
        String::new(),
        "## Checks".to_string(),
        String::new(),
        "| Check | Proves | Owner | Status | Detail |".to_string(),
        "|---|---|---|---|---|".to_string(),
    ]);
    for result in results {
        let gate = result.gate;
        let detail = result.detail.replace('|', "\\|");
        lines.push(format!(
            "| `{}` | {} | [#{}](https://github.com/generalbots/generalbots/issues/{}) | **{}** | {} |",
            gate.id, gate.title, gate.owner, gate.owner, result.status, detail
        ));
    }
    lines.extend([
        String::new(),
        "## How to run it".to_string(),
        String::new(),
        "```bash".to_string(),
        "python3 scripts/prod_readiness.py                  # table, exit 1 on FAIL".to_string(),
        "python3 scripts/prod_readiness.py --json           # machine output".to_string(),
        "python3 scripts/prod_readiness.py --markdown       # rewrite this page".to_string(),
        "python3 scripts/prod_readiness.py --check-markdown # fail when this page drifts".to_string(),
        "```".to_string(),
        String::new(),
        "CI runs it as the `prod-readiness` job in `.github/workflows/ci.yml`: any **FAIL** fails the build, and so does a page that no longer matches the gate output. Regenerate the page instead of editing it.".to_string(),
        String::new(),
        "A **SKIP** row is the to-do list for the program: the owning issue lands the check (a script, a committed baseline or a regression test), and the row flips to **PASS** on the next run without touching this page by hand.".to_string(),
        String::new(),
    ]);
    lines.join("\n")
}

fn as_ordered_json(results: &[ResultRow]) -> OJson {
    let (pass, fail, skip) = tally(results);
    let checks = results
        .iter()
        .map(|result| {
            OJson::Object(vec![
                ("id".to_string(), OJson::Str(result.gate.id.to_string())),
                ("title".to_string(), OJson::Str(result.gate.title.to_string())),
                ("owner".to_string(), OJson::Int(result.gate.owner as i64)),
                ("proves".to_string(), OJson::Str(result.gate.proves.to_string())),
                ("status".to_string(), OJson::Str(result.status.to_string())),
                ("detail".to_string(), OJson::Str(result.detail.clone())),
            ])
        })
        .collect();
    OJson::Object(vec![
        ("epic".to_string(), OJson::Int(EPIC as i64)),
        ("ok".to_string(), OJson::Bool(fail == 0)),
        (
            "summary".to_string(),
            OJson::Object(vec![
                ("PASS".to_string(), OJson::Int(pass as i64)),
                ("FAIL".to_string(), OJson::Int(fail as i64)),
                ("SKIP".to_string(), OJson::Int(skip as i64)),
            ]),
        ),
        ("checks".to_string(), OJson::Array(checks)),
    ])
}

pub fn prod_readiness_main(raw_args: Vec<String>) -> i32 {
    let args = normalize_long_equals(raw_args);
    let mut json = false;
    let mut markdown: Option<String> = None;
    let mut check_markdown: Option<String> = None;
    let mut only: Option<Vec<String>> = None;
    let mut i = 0usize;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--json" => json = true,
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
                    eprintln!("prod_readiness.py: error: {}", msg);
                    return 2;
                }
            },
            _ if arg.starts_with("--") => {
                eprintln!("prod_readiness.py: error: unrecognized arguments: {}", arg);
                return 2;
            }
            _ => {
                eprintln!("prod_readiness.py: error: unrecognized arguments: {}", arg);
                return 2;
            }
        }
        i += 1;
    }
    let root = repo_root();
    let chosen: Vec<&Gate> = match &only {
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
            eprintln!(
                "prod_readiness: unknown gate(s): {}",
                unknown.join(", ")
            );
            return 1;
        }
    }
    let results: Vec<ResultRow> = chosen.into_iter().map(|g| run_gate(g, &root)).collect();
    let (_, fail, _) = tally(&results);
    if json {
        println!("{}", as_ordered_json(&results).to_pretty());
    } else {
        print_table(&results);
    }
    let code = if fail > 0 { 1 } else { 0 };
    if let Some(target) = markdown {
        let path = root.join(&target);
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Err(error) = fs::write(&path, render_markdown(&results)) {
            eprintln!("prod_readiness: cannot write {}: {}", target, error);
            return 1;
        }
        println!("wrote {}", target);
    }
    if let Some(target) = check_markdown {
        let path = root.join(&target);
        if !path.is_file() {
            eprintln!(
                "prod_readiness: {} is missing — run --markdown",
                target
            );
            return 3;
        }
        let expected = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(_) => String::new(),
        };
        if expected != render_markdown(&results) {
            eprintln!(
                "prod_readiness: {} drifted from the gate output — run `python3 scripts/prod_readiness.py --markdown`",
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
                let steps: Vec<OJson> = g
                    .steps
                    .iter()
                    .map(|s| {
                        OJson::Array(s.iter().map(|p| OJson::Str(p.to_string())).collect())
                    })
                    .collect();
                let requires: Vec<OJson> = g
                    .requires
                    .iter()
                    .map(|s| OJson::Str(s.to_string()))
                    .collect();
                let evidence: Vec<OJson> = g
                    .evidence
                    .iter()
                    .map(|(p, m)| {
                        OJson::Array(vec![OJson::Str(p.to_string()), OJson::Str(m.to_string())])
                    })
                    .collect();
                OJson::Object(vec![
                    ("id".to_string(), OJson::Str(g.id.to_string())),
                    ("title".to_string(), OJson::Str(g.title.to_string())),
                    ("owner".to_string(), OJson::Int(g.owner as i64)),
                    ("proves".to_string(), OJson::Str(g.proves.to_string())),
                    ("steps".to_string(), OJson::Array(steps)),
                    ("requires".to_string(), OJson::Array(requires)),
                    ("evidence".to_string(), OJson::Array(evidence)),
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
                        OJson::Array(ids.iter().map(|s| OJson::Str(s.to_string())).collect()),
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
    eprintln!("prod_readiness_gates: unrecognized arguments: {}", args.join(" "));
    2
}
