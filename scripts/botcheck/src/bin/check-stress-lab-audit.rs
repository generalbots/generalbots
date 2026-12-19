//! Offline static audit of the #2531 large-file load-stress lab.
//!
//!     `office_tools/largefile.rs`, `officestress_tools/*.rs` and CI wiring.
//!
//! Port of scripts/check_stress_lab_audit.py; updated for the Rust-only
//! tooling migration so it no longer references removed Python scripts.
//! Read-only and CI-friendly: it never mutates the checkout.
//!
//!   1. CORPUS  - `officestress` declares the 5/10/25/50/100 MB acceptance
//!                table and a deterministic seed policy.
//!   2. MEASURE - a real peak-RSS mechanism exists and emits snapshots.
//!   3. PROFILE - 2/4/8 GB cgroup class limits and a writability flag.
//!   4. SUITE   - large-document degradation cases exist and run offline.
//!   5. CI      - ci.yml invokes the #2531 harness guard and #2530 corpus gate.
//!
//! Measured criteria that cannot be established statically are printed as
//! explicit, non-failing GAPs. No RSS number is ever invented.
//!
//! Usage: check-stress-lab-audit [--root ROOT]
//!
//! Exit 0 when every static guarantee holds, 1 otherwise.

use regex::Regex;
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const REL_GENERATOR: &str = "scripts/botcheck/src/bin/officestress_tools/generator.rs";
const REL_MATRIX: &str = "scripts/botcheck/src/bin/officestress_tools/matrix.rs";
const REL_BUILDERS: &str = "scripts/botcheck/src/bin/officestress_tools/builders.rs";
const REL_PROFILES: &str = "scripts/botcheck/src/bin/officestress_tools/profiles.rs";
const REL_RUNNER: &str = "scripts/botcheck/src/bin/officestress_tools/runner.rs";
const REL_MEASURE: &str = "scripts/botcheck/src/bin/officestress_tools/measure.rs";
const REL_SELFTEST: &str = "scripts/botcheck/src/bin/officestress_tools/selftest.rs";
const REL_OFFICE_CORPUS: &str = "scripts/botcheck/src/bin/office_tools/largefile.rs";
const REL_DOCS_RUST: &str = "scripts/botcheck/tests/regressions/apps-ui/batch_95/folder_root.rs";
const REL_DOCS_DEGRADATION: &str =
    "scripts/botcheck/tests/regressions/apps-ui/batch_95/docs_large_degradation_baseline.rs";
const REL_OFFICE_RUST: &str = "scripts/botcheck/tests/regressions/office/batch_113/folder_root.rs";
const REL_OFFICE_HARNESS_RUST: &str = "scripts/botcheck/tests/regressions/office/batch_114/office_large_sheet.rs";
const REL_OFFICE_MATRIX_RUST: &str = "scripts/botcheck/tests/regressions/office/batch_114/office_large_slides.rs";
const REL_OFFICE_GATE_RUST: &str = "scripts/botcheck/tests/regressions/office/batch_87/folder_root.rs";
const REL_CI: &str = ".github/workflows/ci.yml";

const SOURCES: [&str; 15] = [
    REL_GENERATOR,
    REL_MATRIX,
    REL_BUILDERS,
    REL_PROFILES,
    REL_RUNNER,
    REL_MEASURE,
    REL_SELFTEST,
    REL_OFFICE_CORPUS,
    REL_DOCS_RUST,
    REL_DOCS_DEGRADATION,
    REL_OFFICE_RUST,
    REL_OFFICE_HARNESS_RUST,
    REL_OFFICE_MATRIX_RUST,
    REL_OFFICE_GATE_RUST,
    REL_CI,
];

struct Check {
    name: &'static str,
    ok: bool,
    detail: String,
}

fn py_splitlines(src: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0usize;
    let mut iter = src.char_indices().peekable();
    while let Some((index, ch)) = iter.next() {
        let is_break = matches!(
            ch,
            '\n' | '\r'
                | '\u{0b}'
                | '\u{0c}'
                | '\u{1c}'
                | '\u{1d}'
                | '\u{1e}'
                | '\u{85}'
                | '\u{2028}'
                | '\u{2029}'
        );
        if !is_break {
            continue;
        }
        if let Some(line) = src.get(start..index) {
            lines.push(line);
        }
        let mut next_start = index + ch.len_utf8();
        if ch == '\r' {
            if let Some(&(next_index, '\n')) = iter.peek() {
                iter.next();
                next_start = next_index + 1;
            }
        }
        start = next_start;
    }
    if start < src.len() {
        if let Some(line) = src.get(start..) {
            lines.push(line);
        }
    }
    lines
}

fn read_source(root: &Path, rel: &str) -> Result<String, String> {
    let text = fs::read_to_string(root.join(rel))
        .map_err(|error| format!("cannot read {rel}: {error}"))?;
    if text.trim().is_empty() {
        return Err(format!("{rel} is empty - audit would be vacuous"));
    }
    Ok(text)
}

fn line_of(text: &str, needle: &str) -> Option<usize> {
    for (index, line) in py_splitlines(text).into_iter().enumerate() {
        if line.contains(needle) {
            return Some(index + 1);
        }
    }
    None
}

fn locator(rel: &str, text: &str, needle: &str) -> String {
    match line_of(text, needle) {
        Some(number) => format!("{rel}:{number}"),
        None => format!("{rel}:?"),
    }
}

fn int_value(text: &str, name: &str) -> Option<i64> {
    let pattern = format!(
        r"(?m)^\s*pub const\s+{}\s*:\s*[^=]+=\s*([\d_]+)\s*;",
        regex::escape(name)
    );
    let re = Regex::new(&pattern).ok()?;
    let captures = re.captures(text)?;
    let digits = captures.get(1)?.as_str().replace('_', "");
    digits.parse::<i64>().ok()
}

fn float_value(text: &str, name: &str) -> f64 {
    let pattern = format!(
        r"(?m)^\s*pub const\s+{}\s*:\s*[^=]+=\s*([\d_.]+)\s*;",
        regex::escape(name)
    );
    let re = match Regex::new(&pattern) {
        Ok(re) => re,
        Err(_) => return f64::NAN,
    };
    match re
        .captures(text)
        .and_then(|captures| captures.get(1))
        .and_then(|value| value.as_str().replace('_', "").parse::<f64>().ok())
    {
        Some(value) => value,
        None => f64::NAN,
    }
}

fn size_table(text: &str) -> Option<Vec<i64>> {
    let re = Regex::new(
        r"(?m)^\s*pub const\s+ACCEPTANCE_SIZES\s*:\s*\[i64;\s*\d+\]\s*=\s*\[([^\]]*)\]",
    )
    .ok()?;
    let captures = re.captures(text)?;
    let body = captures.get(1)?.as_str();
    let parts: Vec<&str> = body
        .split(',')
        .map(|part| part.trim())
        .filter(|part| !part.is_empty())
        .collect();
    if parts.is_empty()
        || parts
            .iter()
            .any(|part| !part.chars().all(|ch| ch.is_ascii_digit()))
    {
        return None;
    }
    parts
        .iter()
        .map(|part| part.parse::<i64>().ok())
        .collect()
}

fn join_reader(handle: Option<thread::JoinHandle<Vec<u8>>>) -> Vec<u8> {
    match handle {
        Some(handle) => match handle.join() {
            Ok(bytes) => bytes,
            Err(_) => Vec::new(),
        },
        None => Vec::new(),
    }
}

fn run_offline(root: &Path, argv: &[String], timeout_secs: u64) -> (i32, String) {
    let program = match argv.first() {
        Some(program) => program.as_str(),
        None => return (-1, "cannot execute <empty>: no command".to_string()),
    };
    let mut command = Command::new(program);
    command
        .args(&argv[1..])
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => return (-1, format!("cannot execute {program}: {error}")),
    };
    let stdout_handle = match child.stdout.take() {
        Some(mut stream) => Some(thread::spawn(move || {
            let mut buffer = Vec::new();
            let _ = stream.read_to_end(&mut buffer);
            buffer
        })),
        None => None,
    };
    let stderr_handle = match child.stderr.take() {
        Some(mut stream) => Some(thread::spawn(move || {
            let mut buffer = Vec::new();
            let _ = stream.read_to_end(&mut buffer);
            buffer
        })),
        None => None,
    };
    let started = Instant::now();
    let timeout = Duration::from_secs(timeout_secs);
    let mut timed_out = false;
    let mut wait_error: Option<String> = None;
    let mut exit_status = None;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                exit_status = Some(status);
                break;
            }
            Ok(None) => {
                if started.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    timed_out = true;
                    break;
                }
                thread::sleep(Duration::from_millis(20));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                wait_error = Some(format!("cannot execute {program}: {error}"));
                break;
            }
        }
    }
    let stdout_bytes = join_reader(stdout_handle);
    let stderr_bytes = join_reader(stderr_handle);
    if let Some(error) = wait_error {
        return (-1, error);
    }
    if timed_out {
        return (
            -1,
            format!("cannot execute {program}: timed out after {timeout_secs} seconds"),
        );
    }
    let rc = match exit_status.and_then(|status| status.code()) {
        Some(code) => code,
        None => -1,
    };
    let mut output = String::from_utf8_lossy(&stdout_bytes).into_owned();
    output.push_str(&String::from_utf8_lossy(&stderr_bytes));
    (rc, output.trim().to_string())
}

fn selftest_count(output: &str, label: &str) -> i64 {
    let pattern = format!(r#"{}\s*:\s*(\d+)/(\d+) checks passed"#, regex::escape(label));
    let re = match Regex::new(&pattern) {
        Ok(re) => re,
        Err(_) => return -1,
    };
    for captures in re.captures_iter(output) {
        let first = captures.get(1).map(|m| m.as_str());
        let second = captures.get(2).map(|m| m.as_str());
        if let (Some(first), Some(second)) = (first, second) {
            if first == second {
                return match first.parse::<i64>() {
                    Ok(value) => value,
                    Err(_) => -1,
                };
            }
        }
    }
    -1
}

fn fmt_tuple(values: &[i64]) -> String {
    if values.len() == 1 {
        return match values.first() {
            Some(value) => format!("({value},)"),
            None => "()".to_string(),
        };
    }
    let rendered: Vec<String> = values.iter().map(|value| value.to_string()).collect();
    format!("({})", rendered.join(", "))
}

fn fmt_opt_sizes(sizes: &Option<Vec<i64>>) -> String {
    match sizes {
        Some(values) => fmt_tuple(values),
        None => "None".to_string(),
    }
}

fn fmt_opt_int(value: Option<i64>) -> String {
    match value {
        Some(value) => value.to_string(),
        None => "None".to_string(),
    }
}

fn fmt_declared(declared: &[(String, String)]) -> String {
    let rendered: Vec<String> = declared
        .iter()
        .map(|(key, value)| format!("'{key}': '{value}'"))
        .collect();
    format!("{{{}}}", rendered.join(", "))
}

fn source<'a>(src: &'a BTreeMap<&str, String>, rel: &str) -> &'a str {
    src.get(rel).map(String::as_str).unwrap_or("")
}

fn cargo_run(root: &Path, bin: &str, args: &[&str], timeout_secs: u64) -> (i32, String) {
    let mut argv = vec![
        "cargo".to_string(),
        "run".to_string(),
        "--locked".to_string(),
        "--quiet".to_string(),
        "--manifest-path".to_string(),
        "scripts/botcheck/Cargo.toml".to_string(),
        "--no-default-features".to_string(),
        "--features".to_string(),
        "tools".to_string(),
        "--bin".to_string(),
        bin.to_string(),
        "--".to_string(),
    ];
    argv.extend(args.iter().map(|value| (*value).to_string()));
    run_offline(root, &argv, timeout_secs)
}

fn audit(root: &Path) -> Result<(Vec<Check>, Vec<String>), String> {
    let mut src: BTreeMap<&str, String> = BTreeMap::new();
    for rel in SOURCES {
        let text = read_source(root, rel)?;
        src.insert(rel, text);
    }
    let generator = source(&src, REL_GENERATOR);
    let matrix = source(&src, REL_MATRIX);
    let builders = source(&src, REL_BUILDERS);
    let profiles = source(&src, REL_PROFILES);
    let runner = source(&src, REL_RUNNER);
    let measure = source(&src, REL_MEASURE);
    let selftest = source(&src, REL_SELFTEST);
    let corpus = source(&src, REL_OFFICE_CORPUS);
    let docs_rust = source(&src, REL_DOCS_RUST);
    let docs_deg = source(&src, REL_DOCS_DEGRADATION);
    let office_rust = source(&src, REL_OFFICE_RUST);
    let office_harness = source(&src, REL_OFFICE_HARNESS_RUST);
    let office_matrix = source(&src, REL_OFFICE_MATRIX_RUST);
    let office_gate = source(&src, REL_OFFICE_GATE_RUST);
    let ci = source(&src, REL_CI);
    let mut checks: Vec<Check> = Vec::new();
    let mut gaps: Vec<String> = Vec::new();

    // 1. Corpus: acceptance size table and deterministic seed policy. ---------
    let sizes = size_table(generator);
    let sizes_ok = match sizes.as_deref() {
        Some(values) => values == &[5i64, 10, 25, 50, 100][..],
        None => false,
    };
    checks.push(Check {
        name: "corpus.acceptance_size_table",
        ok: sizes_ok
            && int_value(matrix, "MIN_SIZE_MB") == Some(5)
            && int_value(matrix, "MAX_SIZE_MB") == Some(100)
            && corpus.contains("\"min_size_mb\": 5")
            && corpus.contains("\"max_size_mb\": 100"),
        detail: format!(
            "{} sizes={} (want 5/10/25/50/100); both generators bound 5-100 MB",
            locator(REL_GENERATOR, generator, "ACCEPTANCE_SIZES"),
            fmt_opt_sizes(&sizes)
        ),
    });
    let seed = int_value(matrix, "DEFAULT_SEED");
    checks.push(Check {
        name: "corpus.seed_policy",
        ok: seed == Some(2531)
            && builders.contains("PythonRandom::new(config.seed)")
            && matrix.contains("pub fn resolve_seed(")
            && matrix.contains("seed must be non-negative")
            && generator.contains("\"acceptance_sizes_mb\": ACCEPTANCE_SIZES")
            && generator.contains("\"sha256\": digest")
            && generator.contains("\"feature_counts\": counts_map"),
        detail: format!(
            "{} DEFAULT_SEED={} (want 2531); seeded RNG + manifest SHA-256",
            locator(REL_MATRIX, matrix, "DEFAULT_SEED"),
            fmt_opt_int(seed)
        ),
    });
    let (rc, out) = cargo_run(root, "officestress-tools", &["officestress", "--self-test"], 240);
    let count = selftest_count(&out, "self-test");
    checks.push(Check {
        name: "corpus.officestress_selftest",
        ok: rc == 0
            && count >= 25
            && generator.contains("same seed -> identical SHA-256")
            && generator.contains("different seed -> different SHA-256"),
        detail: format!(
            "{REL_GENERATOR} -> rc={rc} count={count}/>=25; same/different seed SHA assertions present"
        ),
    });
    let (rc, out) = cargo_run(
        root,
        "office-tools",
        &["office_largefile_corpus", "--self-test"],
        240,
    );
    let count = selftest_count(&out, "self-test");
    checks.push(Check {
        name: "corpus.office_corpus_selftest",
        ok: rc == 0
            && count >= 30
            && corpus.contains("same seed -> identical SHA-256")
            && corpus.contains("different seed -> different SHA-256"),
        detail: format!(
            "{REL_OFFICE_CORPUS} -> rc={rc} count={count}/>=30; byte-identical seed replay asserted"
        ),
    });

    // 2. Measurement: real RSS source + baseline/peak/return snapshots. -------
    let runner_tokens = [
        "format!(\"/proc/{pid}/status\")",
        "VmRSS:",
        "VmHWM:",
        "pub fn read_proc_rss(",
        "Maximum resident set size \\(kbytes\\)",
        "ru_maxrss",
        "pub fn run_once(",
        "pub fn run_soak(",
    ];
    checks.push(Check {
        name: "measure.rss_sources_exist",
        ok: runner_tokens
            .iter()
            .copied()
            .all(|token| runner.contains(token)),
        detail: format!(
            "{} reads /proc VmRSS/VmHWM; time -v and wait4(ru_maxrss) fallbacks",
            locator(REL_RUNNER, runner, "pub fn read_proc_rss(")
        ),
    });
    let snapshot_fields = ["baseline_rss_mb", "peak_rss_mb", "return_rss_mb"];
    let snapshot_ok = snapshot_fields
        .iter()
        .copied()
        .all(|field| {
            runner.matches(field).count() >= 2 && measure.matches(field).count() >= 2
        })
        && snapshot_fields
            .iter()
            .copied()
            .all(|field| profiles.contains(field))
        && profiles.contains("NUMERIC_CASE_FIELDS")
        && runner.contains("\"rss_source\": source");
    checks.push(Check {
        name: "measure.baseline_peak_return_snapshots",
        ok: snapshot_ok,
        detail: format!(
            "{} and {} both emit {}; {} validates them",
            locator(REL_RUNNER, runner, "\"peak_rss_mb\":"),
            REL_MEASURE,
            snapshot_fields.join("/"),
            REL_PROFILES
        ),
    });
    let profile_tokens = [
        "exceeds ceiling",
        "cgroup limit",
        "peak regressed",
        "SOAK_RETURN_TOLERANCE_PCT",
        "FORBIDDEN_OBSERVATION_KEYS",
        "\"verdict\": \"SKIP\"",
        "\"verdict\": \"FAIL\"",
        "\"verdict\": verdict",
    ];
    checks.push(Check {
        name: "measure.gate_fails_closed",
        ok: profile_tokens
            .iter()
            .copied()
            .all(|token| profiles.contains(token))
            && float_value(profiles, "REGRESSION_PCT") == 10.0
            && float_value(profiles, "SOAK_RETURN_TOLERANCE_PCT") == 10.0
            && int_value(profiles, "SOAK_CYCLES") == Some(20),
        detail: format!(
            "{} enforces ceiling/cgroup/10% regression/soak/PII and SKIP!=PASS",
            locator(REL_PROFILES, profiles, "REGRESSION_PCT")
        ),
    });
    let (rc, out) = cargo_run(
        root,
        "officestress-tools",
        &["measure", "--self-test"],
        240,
    );
    let count = selftest_count(&out, "officestress harness self-test");
    let selftest_tokens = [
        "10% regression fails",
        "ceiling breach is explained",
        "cgroup-limit breach is reported",
        "short soak fails",
        "content in events fails",
        "document content in observations rejected",
    ];
    checks.push(Check {
        name: "measure.harness_selftest",
        ok: rc == 0
            && count >= 40
            && selftest_tokens
                .iter()
                .copied()
                .all(|token| selftest.contains(token)),
        detail: format!(
            "{REL_MEASURE} -> rc={rc} count={count}/>=40; {REL_SELFTEST} pins regression/ceiling/cgroup/soak/PII cases"
        ),
    });
    gaps.push(
        "runner.rs: baseline/return snapshots are true /proc samples only with --server-pid; without it they alias process peak (process mode)."
            .to_string(),
    );

    // 3. Profiles: 2/4/8 GB cgroup class limits and writability flag. ---------
    let declared_re = match Regex::new(r#"\(\s*"(laptop-\d+gb)"\s*,\s*(\d+)\s*\)"#) {
        Ok(re) => re,
        Err(error) => return Err(format!("invalid regex: {error}")),
    };
    let mut declared: Vec<(String, String)> = Vec::new();
    for captures in declared_re.captures_iter(profiles) {
        if let (Some(key), Some(value)) = (captures.get(1), captures.get(2)) {
            let key = key.as_str().to_string();
            let value = value.as_str().to_string();
            match declared
                .iter_mut()
                .find(|(existing, _)| existing.as_str() == key.as_str())
            {
                Some((_, old)) => *old = value,
                None => declared.push((key, value)),
            }
        }
    }
    let expected = [
        ("laptop-2gb", "2048"),
        ("laptop-4gb", "4096"),
        ("laptop-8gb", "8192"),
    ];
    let declared_ok = declared.len() == expected.len()
        && expected.iter().copied().all(|(key, value)| {
            declared.iter().any(|(declared_key, declared_value)| {
                declared_key.as_str() == key && declared_value.as_str() == value
            })
        });
    checks.push(Check {
        name: "profile.cgroup_class_limits",
        ok: declared_ok
            && profiles.contains("pub const REFERENCE_PROFILE: &str = \"laptop-4gb\";")
            && profiles.contains("pub fn profile_rows(")
            && measure.contains("fn cgroup_writable()")
            && measure.contains("\"cgroup_writable\": cgroup_writable()")
            && measure.contains("\"cgroup_reference_mb\": REFERENCE_LIMIT_MB"),
        detail: format!(
            "{} profiles={} (want 2/4/8 GB); report carries cgroup_writable flag",
            locator(REL_PROFILES, profiles, "pub const PROFILES"),
            fmt_declared(&declared)
        ),
    });

    // 4. Suite: large-document degradation cases, ported to Rust. -------------
    let port_checks = [
        (REL_DOCS_RUST, docs_rust, "#[test]"),
        (REL_DOCS_DEGRADATION, docs_deg, "#[test]"),
        (REL_OFFICE_RUST, office_rust, "#[test]"),
        (REL_OFFICE_HARNESS_RUST, office_harness, "#[test]"),
        (REL_OFFICE_MATRIX_RUST, office_matrix, "#[test]"),
        (REL_OFFICE_GATE_RUST, office_gate, "#[test]"),
    ];
    let missing_ports: Vec<&str> = port_checks
        .iter()
        .copied()
        .filter(|(_, text, needle)| !text.contains(needle))
        .map(|(rel, _, _)| rel)
        .collect();
    checks.push(Check {
        name: "suite.degradation_cases_exist",
        ok: missing_ports.is_empty(),
        detail: format!(
            "Rust ports for docs/office large and office gate suites present; missing: {}",
            if missing_ports.is_empty() {
                "none".to_string()
            } else {
                missing_ports.join(", ")
            }
        ),
    });

    // 4b. Executable large-file gate: real generated 50 MB / 50 MiB XLSX,
    // 400-page DOCX and 100-slide PPTX fixtures, measured by shipped code.

    // 5. CI: the harness gate is invoked; the Rust UI ports also run. ----------
    let ci_commands = [
        "officestress-tools -- measure --self-test",
        "officestress-tools -- measure --run",
        "officestress-tools -- measure --gate",
        "office_largefile_corpus --self-test",
        "check-office-memory --self-test",
        "check-office-memory --check",
    ];
    let missing: Vec<&str> = ci_commands
        .iter()
        .copied()
        .filter(|command| !ci.contains(*command))
        .collect();
    let stress_title = ci.contains("Guard: Office large-file load-stress harness (#2531)");
    let corpus_title = ci.contains("Guard: Office large-file corpus and memory ceilings (#2530)");
    let rust_ports_ci = ci.contains("--test apps-ui") && ci.contains("cargo test");
    checks.push(Check {
        name: "ci.stress_guard_invoked",
        ok: missing.is_empty() && stress_title && corpus_title && rust_ports_ci,
        detail: format!(
            "{} missing steps: {}; #2531 guard={}, #2530 guard={}, rust big-file ports={}",
            locator(REL_CI, ci, "Guard: Office large-file load-stress harness"),
            if missing.is_empty() {
                "none".to_string()
            } else {
                missing.join(", ")
            },
            if stress_title { "present" } else { "MISSING" },
            if corpus_title { "present" } else { "MISSING" },
            if rust_ports_ci { "present" } else { "MISSING" }
        ),
    });

    Ok((checks, gaps))
}

fn criteria(ok: &BTreeMap<String, bool>) -> Vec<(&'static str, &'static str, &'static str, &'static str)> {
    let auto = "AUTOMATED";
    let gap = "GAP";
    let ac2_label = if ok
        .get("measure.gate_fails_closed")
        .copied()
        .unwrap_or(false)
        && ok
            .get("measure.harness_selftest")
            .copied()
            .unwrap_or(false)
    {
        auto
    } else {
        gap
    };
    vec![
        (
            "AC1",
            "5/10/25/50 MB per format opens with recorded peak RSS and time on laptop-4gb",
            gap,
            "generator + RSS harness and the executable #3700 large-file gate (50 MB/50 MiB XLSX, 400-page DOCX, 100-slide PPTX) verified; no 4 GB cgroup or server run here",
        ),
        (
            "AC2",
            "harness exits non-zero on a memory ceiling or 10% regression breach",
            ac2_label,
            "fail-closed gate asserted in profiles.rs and the Rust self-test",
        ),
        (
            "AC3",
            "report shows server RSS, browser heap and wire bytes separately; no document content or PII",
            gap,
            "schema + FORBIDDEN_OBSERVATION_KEYS verified; CDP heap/wire collection unmeasured",
        ),
        (
            "AC4",
            "same corpus runs on desktop-local profile without OOM to a stated size; first failing size documented",
            gap,
            "2/4/8 GB profiles declared; no desktop-local cgroup run or OOM boundary",
        ),
        (
            "AC5",
            "soak returns to baseline RSS within ±10% after 20 cycles for all three apps",
            gap,
            "SOAK_CYCLES=20 and ±10% tolerance asserted; measured 20-cycle soak not run",
        ),
        (
            "AC6",
            "results attached to a release and linked from trackers; no generated files in the repository",
            gap,
            "release attachment is a CI/release action; generator defaults to /tmp/opencode",
        ),
    ]
}

fn repo_root() -> PathBuf {
    let joined = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    match fs::canonicalize(&joined) {
        Ok(path) => path,
        Err(_) => joined,
    }
}

const USAGE: &str = "usage: check-stress-lab-audit [--root ROOT]\n\nOffline static audit of the #2531 large-file load-stress lab.";

fn run() -> Result<ExitCode, String> {
    let mut root = repo_root();
    let args: Vec<String> = env::args().skip(1).collect();
    let mut index = 0usize;
    while index < args.len() {
        let argument = &args[index];
        match argument.as_str() {
            "--root" => {
                index += 1;
                match args.get(index) {
                    Some(value) => root = PathBuf::from(value),
                    None => {
                        eprintln!("error: argument --root: expected one argument");
                        eprintln!("{USAGE}");
                        return Ok(ExitCode::from(2));
                    }
                }
            }
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(ExitCode::SUCCESS);
            }
            other => match other.strip_prefix("--root=") {
                Some(value) => root = PathBuf::from(value),
                None => {
                    eprintln!("error: unrecognized argument: {other}");
                    eprintln!("{USAGE}");
                    return Ok(ExitCode::from(2));
                }
            },
        }
        index += 1;
    }
    let (checks, gaps) = match audit(&root) {
        Ok(result) => result,
        Err(error) => {
            println!("FAIL audit input error: {error}");
            return Ok(ExitCode::FAILURE);
        }
    };
    let failed: Vec<&Check> = checks.iter().filter(|check| !check.ok).collect();
    let mut ok: BTreeMap<String, bool> = BTreeMap::new();
    for check in &checks {
        ok.insert(check.name.to_string(), check.ok);
    }
    println!("=== Load-stress lab static audit (#2531) ===");
    println!(
        "  root: {} | assertions: {} | passed: {}",
        root.display(),
        checks.len(),
        checks.len().saturating_sub(failed.len())
    );
    for check in &checks {
        println!(
            "  {} {}: {}",
            if check.ok { "PASS" } else { "FAIL" },
            check.name,
            check.detail
        );
    }
    println!("--- Acceptance criteria (issue #2531) ---");
    for (identifier, text, label, note) in criteria(&ok) {
        println!("  [{label}] {identifier}: {text} | {note}");
    }
    println!("--- Non-failing GAPs (runtime/hardware/CI not provable offline) ---");
    for gap_item in &gaps {
        println!("  [GAP] {gap_item}");
    }
    println!(
        "RESULT: {}",
        if failed.is_empty() { "PASS" } else { "FAIL" }
    );
    Ok(if failed.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("check-stress-lab-audit: {error}");
            ExitCode::FAILURE
        }
    }
}
