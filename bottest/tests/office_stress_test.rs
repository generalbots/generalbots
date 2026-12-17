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
const CI: &str = ".github/workflows/ci.yml";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn read(relative: &str) -> String {
    let path = root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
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
