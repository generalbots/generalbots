//! Q04 (#4718) — Rust Office workload profiles, budgets and measurement gate.
//!
//! The declared matrix lives in `ops/office-slo.yaml` under `office_q04`.
//! This module turns that declaration into a repeatable cold/warm measurement
//! plan, validates real hardware reports, and fails closed on missing samples
//! or exceeded budgets. It never fabricates a latency, RSS or byte count:
//! declarations are budgets only, and absent measurements stay UNVERIFIED.

use std::collections::BTreeMap;
use std::path::PathBuf;

pub const ISSUE: i64 = 4718;
pub const TASK: &str = "Q04";
pub const BASELINE_TASK: &str = "A02";
pub const SCHEMA: i64 = 2;
pub const COLD_SAMPLES: i64 = 3;
pub const WARM_SAMPLES: i64 = 3;
pub const REGRESSION_PCT: f64 = 10.0;
pub const REGRESSION_AGGREGATION: &str = "median_of_samples";

pub const HARDWARE_FIELDS: [&str; 5] = [
    "cpu_model",
    "logical_cpus",
    "memory_bytes",
    "os_kernel",
    "runner_id",
];
pub const METRIC_FIELDS: [&str; 8] = [
    "peak_rss_bytes",
    "decoded_bytes",
    "open_latency_ms",
    "first_viewport_ms",
    "edit_latency_ms",
    "save_latency_ms",
    "cancellation_time_ms",
    "bytes_rewritten",
];
/// Fields that the external workload adapter writes to `{sample_file}`. The
/// harness adds `peak_rss_bytes` from its own process measurement.
pub const SAMPLE_INPUT_FIELDS: [&str; 7] = [
    "decoded_bytes",
    "open_latency_ms",
    "first_viewport_ms",
    "edit_latency_ms",
    "save_latency_ms",
    "cancellation_time_ms",
    "bytes_rewritten",
];
/// Declared SLO metrics that the current measurement contract cannot prove.
/// They are reported as explicitly UNVERIFIED, never as PASS.
pub const UNVERIFIED_METRICS: [&str; 2] = ["bytes_read", "peak_heap_bytes"];
/// Per-sample provenance required in schema v2 reports. The numeric sample
/// contract stays the seven `SAMPLE_INPUT_FIELDS`; the adapter adds one
/// boolean `fallback_used` flag and the harness adds the rest.
pub const SAMPLE_PROVENANCE_FIELDS: [&str; 7] = [
    "rss_source",
    "baseline_rss_mb",
    "return_rss_mb",
    "fixture_actual_bytes",
    "fixture_sha256",
    "fallback_used",
    "cache_state",
];
pub const CACHE_CONTROL_VERIFIED_COLD: &str = "verified-cold";
pub const CACHE_CONTROL_UNVERIFIED: &str = "unverified";
/// Generated `officestress:` fixtures share the #2530 corpus bounds declared in
/// `ops/office-slo.yaml`; bundled small/typical fixtures are exact-byte checked
/// against their own declaration instead.
pub const GENERATED_FIXTURE_MIN_BYTES: u64 = 5 * 1024 * 1024;
pub const GENERATED_FIXTURE_MAX_BYTES: u64 = 100 * 1024 * 1024;
pub const RUNNER_IDENTITY_SEMANTICS: &str =
    "runner_id is Q04_RUNNER_ID > GITHUB_RUN_ID > HOSTNAME; it identifies the host/run only, not CPU or memory equivalence";
const REQUIRED_APPS: [&str; 3] = ["docs", "sheets", "slides"];
const REQUIRED_CLASSES: [&str; 3] = ["small", "typical", "large"];
const ALLOWED_FORMATS: [&str; 3] = ["docx", "xlsx", "pptx"];
const FORBIDDEN_KEYS: [&str; 14] = [
    "content", "text", "document", "body", "value", "cells", "paragraphs", "rows", "payload",
    "data", "snippet", "raw", "html", "xml",
];

const DEFAULT_OUT: &str = "/tmp/opencode/officestress-q04";
const DEFAULT_REPORT: &str = "/tmp/opencode/officestress-q04/report.json";
const USAGE: &str = "usage: officestress-tools q04 [--self-test | --plan | --run | --gate]\n\
  [--config PATH] [--report PATH] [--baseline PATH] [--out DIR]\n\
  [--workload-cmd TEMPLATE] [--cache-control-cmd CMD] [--release-profile NAME]\n\
  [--timeout SECONDS] [--require-runtime] [--json]";

#[derive(Debug, Clone)]
pub struct WorkloadSpec {
    pub id: String,
    pub app: String,
    pub class: String,
    pub format: String,
    pub fixture: String,
    pub fixture_bytes: u64,
    pub budgets: BTreeMap<String, f64>,
    pub cold_samples: i64,
    pub warm_samples: i64,
}

#[path = "q04_config.rs"]
mod config;
#[path = "q04_validate.rs"]
mod validate;
#[path = "q04_evaluate.rs"]
mod evaluate;
#[path = "q04_runner.rs"]
mod runner_ext;
#[path = "q04_cli.rs"]
mod cli;
#[path = "q04_selftest.rs"]
mod selftest;

pub use cli::run_cli;
pub use evaluate::{build_plan, evaluate_report, render};

#[derive(Debug, Clone)]
struct Args {
    action: String,
    config: PathBuf,
    report: PathBuf,
    baseline: Option<PathBuf>,
    workload_cmd: Option<String>,
    cache_control_cmd: Option<String>,
    release_profile: String,
    out: PathBuf,
    timeout: i64,
    require_runtime: bool,
    json: bool,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            action: String::new(),
            config: config::default_config(),
            report: PathBuf::from(DEFAULT_REPORT),
            baseline: None,
            workload_cmd: None,
            cache_control_cmd: None,
            release_profile: std::env::var("Q04_RELEASE_PROFILE")
                .ok()
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| "unspecified".to_string()),
            out: PathBuf::from(DEFAULT_OUT),
            timeout: crate::runner::DEFAULT_TIMEOUT_S,
            require_runtime: false,
            json: false,
        }
    }
}

pub fn self_test() -> i32 {
    selftest::self_test_with_config(&config::default_config())
}
