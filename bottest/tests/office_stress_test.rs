//! Office large-file load-stress harness (#2531) — offline contract tests.
//!
//! The executable Port lives in `scripts/botcheck` (`officestress-tools` and
//! `office-tools`). These Rust-only tests assert the source contract and CI
//! wiring without spawning Python, cargo, a server or a browser. The real
//! `measure --self-test` execution runs in the CI `slo` job.

use std::fs;
use std::path::{Path, PathBuf};

const GENERATOR: &str = "scripts/botcheck/src/bin/officestress_tools/generator.rs";
const RUNNER: &str = "scripts/botcheck/src/bin/officestress_tools/runner.rs";
const PROFILES: &str = "scripts/botcheck/src/bin/officestress_tools/profiles.rs";
const SELFTEST: &str = "scripts/botcheck/src/bin/officestress_tools/selftest.rs";
const Q04_PARTS: [&str; 7] = [
    "scripts/botcheck/src/bin/officestress_tools/q04.rs",
    "scripts/botcheck/src/bin/officestress_tools/q04_config.rs",
    "scripts/botcheck/src/bin/officestress_tools/q04_validate.rs",
    "scripts/botcheck/src/bin/officestress_tools/q04_evaluate.rs",
    "scripts/botcheck/src/bin/officestress_tools/q04_runner.rs",
    "scripts/botcheck/src/bin/officestress_tools/q04_cli.rs",
    "scripts/botcheck/src/bin/officestress_tools/q04_selftest.rs",
];
const OFFICESTRESS_TOOLS: &str = "scripts/botcheck/src/bin/officestress-tools.rs";
const SLO: &str = "ops/office-slo.yaml";
const CI: &str = ".github/workflows/ci.yml";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn read(relative: &str) -> String {
    let path = root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn read_q04() -> String {
    Q04_PARTS
        .iter()
        .map(|path| read(path))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn harness_self_test_passes_offline_contract() {
    let selftest = read(SELFTEST);
    for marker in [
        "officestress harness self-test",
        "SKIP report is valid",
        "SKIP never becomes PASS",
        "over-ceiling fails",
        "ceiling breach is explained",
        "cgroup-limit breach is reported",
        "10% regression fails",
        "short soak fails",
        "content in events fails",
        "document content in observations rejected",
    ] {
        assert!(
            selftest.contains(marker),
            "officestress self-test lost marker: {marker}"
        );
    }
    let runner = read(RUNNER);
    for marker in ["VmRSS:", "VmHWM:", "read_proc_rss", "ru_maxrss"] {
        assert!(runner.contains(marker), "runner lost marker: {marker}");
    }
    let generator = read(GENERATOR);
    assert!(
        generator.contains("same seed -> identical SHA-256")
            || generator.contains("deterministic"),
        "generator must keep the deterministic self-test assertions"
    );
}

#[test]
fn runtime_less_run_is_an_explicit_skip_contract() {
    let selftest = read(SELFTEST);
    for marker in [
        "SKIP run exits 0 without --require-runtime",
        "stored SKIP report is explicit",
        "SKIP carries no fabricated cases",
    ] {
        assert!(
            selftest.contains(marker),
            "SKIP contract lost marker: {marker}"
        );
    }
}

#[test]
fn require_runtime_promotes_skip_to_failure_contract() {
    let selftest = read(SELFTEST);
    assert!(
        selftest.contains("--require-runtime turns SKIP into exit 2"),
        "strict SKIP contract lost"
    );
}

#[test]
fn gate_fails_closed_on_a_breach_contract() {
    let profiles = read(PROFILES);
    for marker in ["exceeds ceiling", "cgroup limit", "peak regressed", "verdict"] {
        assert!(
            profiles.contains(marker),
            "gate contract lost marker: {marker}"
        );
    }
    let selftest = read(SELFTEST);
    assert!(
        selftest.contains("gate CLI fails closed on a breach"),
        "gate CLI failure self-test lost"
    );
    let ci = read(CI);
    for command in [
        "officestress-tools -- measure --self-test",
        "officestress-tools -- measure --run",
        "officestress-tools -- measure --gate",
    ] {
        assert!(
            ci.contains(command),
            "CI is missing Rust load-stress command: {command}"
        );
    }
    assert!(
        !ci.contains("bottest/tools/officestress/os_measure.py"),
        "CI still invokes the removed Python harness"
    );
}

#[test]
fn q04_declaration_covers_workloads_metrics_budgets_and_deterministic_samples() {
    let slo = read(SLO);
    for marker in [
        "office_q04:",
        "issue: 4718",
        "task: Q04",
        "baseline_task: A02",
        "status: declared-pending-measurement",
        "cold_samples: 3",
        "warm_samples: 3",
        "aggregation: per_sample_max",
        "blocked_scope:",
        "docs-small",
        "docs-typical",
        "docs-large",
        "sheets-small",
        "sheets-typical",
        "sheets-large",
        "slides-small",
        "slides-typical",
        "slides-large",
        "peak_rss_bytes",
        "decoded_bytes",
        "open_latency_ms",
        "first_viewport_ms",
        "edit_latency_ms",
        "save_latency_ms",
        "cancellation_time_ms",
        "bytes_rewritten",
        "cpu_model",
        "logical_cpus",
        "memory_bytes",
        "os_kernel",
        "runner_id",
    ] {
        assert!(slo.contains(marker), "Q04 declaration lost marker: {marker}");
    }
    let q04 = read_q04();
    for marker in [
        "pub const ISSUE: i64 = 4718;",
        "pub const BASELINE_TASK: &str = \"A02\";",
        "pub const COLD_SAMPLES: i64 = 3;",
        "pub const WARM_SAMPLES: i64 = 3;",
        "pub const METRIC_FIELDS: [&str; 8]",
        "pub const HARDWARE_FIELDS: [&str; 5]",
        "Q04 plan contains no measurements",
    ] {
        assert!(q04.contains(marker), "Q04 harness lost marker: {marker}");
    }
}

#[test]
fn q04_self_test_proves_missing_measurements_and_budgets_fail_closed() {
    let q04 = read_q04();
    for marker in [
        "Q04 plan contains no measurements",
        "Q04 missing cold sample stays UNVERIFIED",
        "Q04 short sample count stays UNVERIFIED",
        "Q04 missing cancellation_time_ms stays UNVERIFIED",
        "Q04 content key in sample is rejected",
        "Q04 missing hardware stays UNVERIFIED",
        "Q04 over-budget",
        "Q04 matching-hardware systematic 10% median regression fails",
        "Q04 zero {metric} stays UNVERIFIED",
        "Q04 mismatched hardware comparison stays UNVERIFIED",
        "Q04 UNVERIFIED report never becomes PASS",
        "Q04 gate CLI fails closed on UNVERIFIED",
        "Q04 gate CLI passes an in-budget report",
        "Q04 A02 comparison stays UNVERIFIED without measurements",
    ] {
        assert!(q04.contains(marker), "Q04 self-test lost marker: {marker}");
    }
}

#[test]
fn q04_runner_contract_measures_rss_latency_and_bytes_without_content() {
    let q04 = read_q04();
    for marker in [
        "peak_rss_mb",
        "peak_rss_bytes",
        "decoded_bytes",
        "open_latency_ms",
        "first_viewport_ms",
        "edit_latency_ms",
        "save_latency_ms",
        "cancellation_time_ms",
        "bytes_rewritten",
        "sample_file",
        "hardware.cpu_model",
        "hardware.memory_bytes",
        "forbidden_problem",
        "never invented",
        "officestress:",
        "generate_corpus",
    ] {
        assert!(q04.contains(marker), "Q04 runner contract lost marker: {marker}");
    }
    let tools = read(OFFICESTRESS_TOOLS);
    for marker in [
        "mod q04;",
        "q04::run_cli",
        "let q04_code = q04::self_test();",
    ] {
        assert!(
            tools.contains(marker),
            "officestress-tools lost Q04 wiring marker: {marker}"
        );
    }
    let ci = read(CI);
    assert!(
        ci.contains("officestress-tools -- measure --self-test"),
        "CI must keep running the harness self-test (which now includes Q04)"
    );
}
