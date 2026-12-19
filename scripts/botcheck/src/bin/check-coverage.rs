//! Per-crate coverage gate and ratchet (#2074, #2119): reads a cargo-llvm-cov
//! JSON export, drops excluded paths from `coverage-exclusions.toml`, and
//! compares percentages against floors and `issues/coverage/baseline.json`.
//! Exit codes: 0 = pass, 1 = floor/baseline failure or invalid exclusion, 2 = usage/config error.
use regex::Regex;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};
use toml::Value as TomlValue;
const DEFAULT_CONFIG: &str = "coverage-exclusions.toml";
const DEFAULT_BASELINE: &str = "issues/coverage/baseline.json";
const METRICS: [&str; 3] = ["lines", "functions", "branches"];
const MIN_REASON_CHARS: usize = 20;
const BASELINE_NOTE: &str = "Ratchet baseline: scripts/check_coverage.py fails when a crate measures below these values. Raise with --record-baseline; the writer never lowers a value.";
type Baseline = BTreeMap<String, BTreeMap<String, f64>>;
struct Config { value: TomlValue, text: String }
struct Floors { entries: BTreeMap<String, Floor>, order: Vec<String> }
#[derive(Clone)]
struct Floor { values: BTreeMap<String, f64>, enforce: bool }
struct Exclusion { path: String }
struct SummaryResult { measured_files: usize, percent: BTreeMap<String, Option<f64>> }
impl Floor {
    fn metric(&self, metric: &str) -> f64 { self.values.get(metric).copied().unwrap_or(0.0) }
}
fn round2(value: f64) -> f64 { (value * 100.0).round() / 100.0 }
fn py_truthy(value: &TomlValue) -> bool {
    match value {
        TomlValue::String(text) => !text.is_empty(), TomlValue::Integer(n) => *n != 0,
        TomlValue::Float(n) => *n != 0.0, TomlValue::Boolean(f) => *f, TomlValue::Datetime(_) => true,
        TomlValue::Array(items) => !items.is_empty(), TomlValue::Table(table) => !table.is_empty(),
    }
}
fn toml_string(value: &TomlValue) -> String {
    match value {
        TomlValue::String(text) => text.clone(), TomlValue::Integer(n) => n.to_string(),
        TomlValue::Float(n) => n.to_string(),
        TomlValue::Boolean(f) => if *f { "True" } else { "False" }.to_string(),
        TomlValue::Datetime(v) => v.to_string(), TomlValue::Array(_) | TomlValue::Table(_) => value.to_string(),
    }
}
fn load_config(path: &Path) -> Result<Config, String> {
    if !path.is_file() { return Err(format!("{} is missing", path.display())); }
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let value: TomlValue = toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Config { value, text })
}
fn glob_to_regex(pattern: &str) -> Result<Regex, String> {
    let mut pattern = pattern.to_string();
    if pattern.ends_with('/') { pattern.push_str("**"); }
    let chars: Vec<char> = pattern.chars().collect();
    let (mut out, mut index) = (String::new(), 0usize);
    while index < chars.len() {
        let ch = chars[index];
        if ch == '*' {
            if chars.get(index + 1) == Some(&'*') { out.push_str(".*"); index += 2; continue; }
            out.push_str("[^/]*");
        } else { out.push_str(&regex::escape(&ch.to_string())); }
        index += 1;
    }
    Regex::new(&format!("(?:^|/){out}$")).map_err(|e| e.to_string())
}
fn validate(config: &Config, floors: &Floors) -> Result<Vec<Exclusion>, String> {
    let mut exclusions = Vec::new();
    let entries = match config.value.get("exclusion") {
        Some(TomlValue::Array(items)) => items.as_slice(),
        _ => &[],
    };
    for (offset, entry) in entries.iter().enumerate() {
        let where_ = format!("[[exclusion]] #{}", offset + 1);
        let table = match entry {
            TomlValue::Table(table) => table,
            _ => return Err(format!("{where_} is missing path, reason, issue")),
        };
        let missing: Vec<&str> = ["path", "reason", "issue"].iter()
            .filter(|key| !table.get(**key).map(py_truthy).unwrap_or(false)).map(|key| *key).collect();
        if !missing.is_empty() { return Err(format!("{where_} is missing {}", missing.join(", "))); }
        let path = table.get("path").map(toml_string).unwrap_or_default().trim().to_string();
        let reason = table.get("reason").map(toml_string).unwrap_or_default().trim().to_string();
        if reason.chars().count() < MIN_REASON_CHARS {
            return Err(format!("{where_} ({path}) needs a real reason (>= {MIN_REASON_CHARS} chars)"));
        }
        if !path.contains("/src/") { return Err(format!("{where_} ({path}) must point inside a crate's src/ tree; a whole crate cannot be excluded")); }
        let trimmed = path.trim_end_matches('/');
        for crate_name in floors.entries.keys() {
            if trimmed == format!("{crate_name}/src") || trimmed == crate_name {
                return Err(format!("{where_} ({path}) would exclude the whole `{crate_name}` crate, which carries a coverage floor"));
            }
        }
        let valid_issue = match table.get("issue") {
            Some(TomlValue::Integer(_) | TomlValue::Float(_) | TomlValue::Boolean(_)) => true,
            Some(TomlValue::String(text)) => text.trim().parse::<i64>().is_ok(), _ => false,
        };
        if !valid_issue { return Err(format!("{where_} ({path}) has an invalid issue")); }
        exclusions.push(Exclusion { path });
    }
    Ok(exclusions)
}
fn floor_order_from_text(text: &str, table: &toml::map::Map<String, TomlValue>) -> Vec<String> {
    let mut order: Vec<String> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        let Some(name) = trimmed.strip_prefix("[floors.").and_then(|rest| rest.strip_suffix(']')) else { continue };
        let name = name.trim().trim_matches('"').trim_matches('\'');
        if table.contains_key(name) && !order.iter().any(|key| key == name) { order.push(name.to_string()); }
    }
    order
}
fn parse_floors(config: &Config) -> Result<Floors, String> {
    let raw_floors = config.value.get("floors").and_then(TomlValue::as_table)
        .ok_or_else(|| "no [floors] table: every measured crate needs a floor".to_string())?;
    if raw_floors.is_empty() { return Err("no [floors] table: every measured crate needs a floor".to_string()); }
    let mut entries = BTreeMap::new();
    for (crate_name, entry) in raw_floors {
        let Some(table) = entry.as_table() else {
            return Err(format!("[floors.{crate_name}] lines must be a percentage in 0..=100"));
        };
        let mut values = BTreeMap::new();
        for metric in METRICS {
            let value = match table.get(metric) {
                Some(TomlValue::Integer(n)) => *n as f64, Some(TomlValue::Float(n)) => *n,
                _ => return Err(format!("[floors.{crate_name}] {metric} must be a percentage in 0..=100")),
            };
            if !(0.0..=100.0).contains(&value) {
                return Err(format!("[floors.{crate_name}] {metric} must be a percentage in 0..=100"));
            }
            values.insert(metric.to_string(), value);
        }
        let enforce = table.get("enforce").map(py_truthy).unwrap_or(false);
        entries.insert(crate_name.clone(), Floor { values, enforce });
    }
    let mut order = floor_order_from_text(&config.text, raw_floors);
    for key in entries.keys() { if !order.iter().any(|seen| seen == key) { order.push(key.clone()); } }
    Ok(Floors { entries, order })
}
fn json_int(value: Option<&Value>) -> i64 {
    match value {
        Some(Value::Number(number)) => number.as_i64()
            .or_else(|| number.as_u64().and_then(|n| i64::try_from(n).ok()))
            .or_else(|| number.as_f64().map(|n| n as i64)).unwrap_or(0),
        Some(Value::String(text)) => text.trim().parse::<i64>().unwrap_or(0),
        Some(Value::Bool(flag)) => i64::from(*flag),
        _ => 0,
    }
}
fn summarize(report: &Value, exclusions: &[Exclusion]) -> Result<SummaryResult, String> {
    let data = report.get("data").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    let Some(first) = data.first() else { return Err("the coverage report has no `data` section".to_string()); };
    let files = first.get("files").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    let patterns: Vec<Regex> = exclusions.iter().map(|e| glob_to_regex(&e.path)).collect::<Result<Vec<Regex>, String>>()?;
    let mut totals: BTreeMap<&str, (i64, i64)> = METRICS.iter().map(|m| (*m, (0, 0))).collect();
    let mut measured = 0usize;
    for entry in files {
        let filename = entry.get("filename").and_then(Value::as_str).unwrap_or("");
        if patterns.iter().any(|pattern| pattern.is_match(filename)) { continue; }
        measured += 1;
        let summary = entry.get("summary");
        for metric in METRICS {
            let bucket = summary.and_then(|value| value.get(metric));
            let count = json_int(bucket.and_then(|value| value.get("count")));
            let covered = json_int(bucket.and_then(|value| value.get("covered")));
            if let Some(total) = totals.get_mut(metric) { total.0 += count; total.1 += covered; }
        }
    }
    let mut percent = BTreeMap::new();
    for metric in METRICS {
        let (count, covered) = totals.get(metric).copied().unwrap_or((0, 0));
        percent.insert(metric.to_string(), if count == 0 { None } else { Some(round2(100.0 * covered as f64 / count as f64)) });
    }
    Ok(SummaryResult { measured_files: measured, percent })
}
fn format_row(crate_name: &str, result: &SummaryResult, floor: &Floor) -> String {
    let mut cells = Vec::new();
    for metric in METRICS {
        let shown = match result.percent.get(metric).copied().flatten() {
            Some(number) => format!("{number:.2}%"), None => "n/a".to_string(),
        };
        cells.push(format!("{metric} {shown} (floor {:.1}%)", floor.metric(metric)));
    }
    let mode = if floor.enforce { "gate" } else { "report-only" };
    format!("| `{crate_name}` | {} | {} | {mode} |", cells.join(" | "), result.measured_files)
}
fn append_step_summary(line: &str) -> Result<(), String> {
    let Ok(summary_file) = env::var("GITHUB_STEP_SUMMARY") else { return Ok(()); };
    if summary_file.is_empty() { return Ok(()); }
    let existing_len = fs::metadata(&summary_file).map(|meta| meta.len()).unwrap_or(0);
    let mut handle = fs::OpenOptions::new().create(true).append(true).open(&summary_file)
        .map_err(|e| format!("{summary_file}: {e}"))?;
    if existing_len == 0 {
        writeln!(handle, "| crate | metrics | measured files | mode |").map_err(|e| format!("{summary_file}: {e}"))?;
        writeln!(handle, "|---|---|---|---|").map_err(|e| format!("{summary_file}: {e}"))?;
    }
    writeln!(handle, "{line}").map_err(|e| format!("{summary_file}: {e}"))
}
fn compare_baseline(crate_name: &str, result: &SummaryResult, baseline: &Baseline) -> Vec<String> {
    let Some(recorded) = baseline.get(crate_name) else { return vec!["no baseline entry".to_string()]; };
    let mut drops = Vec::new();
    for metric in METRICS {
        let Some(current) = result.percent.get(metric).copied().flatten() else { continue };
        let Some(floor) = recorded.get(metric).copied() else { continue };
        if current < floor { drops.push(format!("{metric} {current:.2}% is below the {floor:.2}% baseline")); }
    }
    drops
}
fn load_baseline(path: &Path) -> Result<Baseline, String> {
    if !path.is_file() { return Ok(Baseline::new()); }
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let payload: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let Some(crates) = payload.get("crates").and_then(Value::as_object) else { return Err(format!("{}: missing the `crates` object", path.display())); };
    let mut parsed = Baseline::new();
    for (crate_name, entry) in crates {
        let Some(table) = entry.as_object() else { return Err(format!("{}: `{crate_name}` must be an object", path.display())); };
        let mut values = BTreeMap::new();
        for metric in METRICS {
            let Some(value) = table.get(metric).and_then(Value::as_f64).filter(|n| (0.0..=100.0).contains(n)) else {
                return Err(format!("{}: `{crate_name}.{metric}` must be a percentage", path.display()));
            };
            values.insert(metric.to_string(), value);
        }
        parsed.insert(crate_name.clone(), values);
    }
    Ok(parsed)
}
fn py_float(value: f64) -> String {
    let rendered = format!("{value:?}");
    if rendered.contains('.') || rendered.contains('e') || rendered.contains('E') { rendered } else { format!("{rendered}.0") }
}
fn record_baseline(path: &Path, crate_name: &str, result: &SummaryResult) -> Result<BTreeMap<String, f64>, String> {
    let mut baseline = load_baseline(path)?;
    let current = baseline.get(crate_name).cloned().unwrap_or_default();
    let mut updated: BTreeMap<String, f64> = BTreeMap::new();
    for metric in METRICS {
        let measured = result.percent.get(metric).copied().flatten();
        let previous = current.get(metric).copied().unwrap_or(0.0);
        let value = match measured { None => round2(previous), Some(number) => round2(previous.max(number)) };
        updated.insert(metric.to_string(), value);
    }
    baseline.insert(crate_name.to_string(), updated.clone());
    if let Some(parent) = path.parent() { fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?; }
    let note = serde_json::to_string(BASELINE_NOTE).map_err(|e| e.to_string())?;
    let mut out = String::from("{\n  \"meta\": {\n    \"issue\": 2119,\n    \"tool\": \"cargo-llvm-cov\",\n    \"note\": ");
    out.push_str(&note);
    out.push_str("\n  },\n  \"crates\": {");
    if baseline.is_empty() { out.push_str("}\n}\n"); } else {
        out.push('\n');
        let total = baseline.len();
        for (idx, (key, values)) in baseline.iter().enumerate() {
            let key_json = serde_json::to_string(key).map_err(|e| e.to_string())?;
            out.push_str(&format!("    {key_json}: {{\n"));
            for (position, metric) in METRICS.iter().enumerate() {
                let value = values.get(*metric).copied().unwrap_or(0.0);
                let comma = if position + 1 < METRICS.len() { "," } else { "" };
                out.push_str(&format!("      \"{metric}\": {}{comma}\n", py_float(value)));
            }
            out.push_str(if idx + 1 < total { "    },\n" } else { "    }\n" });
        }
        out.push_str("  }\n}\n");
    }
    fs::write(path, out).map_err(|e| format!("{}: {e}", path.display()))?;
    let rendered: Vec<String> = METRICS.iter()
        .map(|metric| format!("'{metric}': {}", py_float(updated.get(*metric).copied().unwrap_or(0.0)))).collect();
    println!("baseline: recorded {crate_name} {{{}}}", rendered.join(", "));
    Ok(updated)
}
fn check(crate_name: &str, report_path: &Path, config: &Config, baseline: Option<&Baseline>,
         baseline_path: Option<&Path>, record: bool) -> Result<i32, String> {
    let floors = parse_floors(config)?;
    let exclusions = validate(config, &floors)?;
    let Some(floor) = floors.entries.get(crate_name).cloned() else { return Err(format!("`{crate_name}` has no [floors.{crate_name}] entry")); };
    let text = fs::read_to_string(report_path).map_err(|e| format!("{}: {e}", report_path.display()))?;
    let report: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", report_path.display()))?;
    let result = summarize(&report, &exclusions)?;
    if result.measured_files == 0 { return Err(format!("every file of `{crate_name}` is excluded; a floored crate must keep code to measure")); }
    let line = format_row(crate_name, &result, &floor);
    println!("{line}"); append_step_summary(&line)?;
    let mut failures = Vec::new();
    for metric in METRICS {
        let Some(value) = result.percent.get(metric).copied().flatten() else { continue };
        let target = floor.metric(metric);
        if value < target { failures.push(format!("{metric} {value:.2}% is below the {target:.1}% floor")); }
    }
    if !failures.is_empty() {
        let message = format!("{crate_name}: {}", failures.join("; "));
        if floor.enforce { println!("error: {message}"); return Ok(1); }
        println!("warning (report-only): {message}");
    }
    if record { if let Some(path) = baseline_path { let _ = record_baseline(path, crate_name, &result)?; return Ok(0); } }
    let Some(baseline) = baseline else { return Ok(0) };
    let drops = compare_baseline(crate_name, &result, baseline);
    if !drops.is_empty() {
        let message = format!("{crate_name} ratchet: {}", drops.join("; "));
        if floor.enforce {
            println!("error: {message}");
            println!("error: coverage may not decrease; add tests, or raise the baseline on purpose with --record-baseline");
            return Ok(1);
        }
        println!("warning (report-only ratchet): {message}");
    }
    Ok(0)
}
fn list_crates(config: &Config) -> Result<i32, String> {
    let floors = parse_floors(config)?;
    let _ = validate(config, &floors)?;
    println!("crates={}", serde_json::to_string(&floors.order).map_err(|e| e.to_string())?);
    Ok(0)
}
fn self_test_report(lines_covered: i64, lines_total: i64, extra: Option<&str>) -> Value {
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let file = |name: String, lines: i64, covered: i64, other: i64| json!({"filename": name, "summary": {
        "lines": {"count": lines, "covered": covered}, "functions": {"count": 10, "covered": other}, "branches": {"count": 10, "covered": other}}});
    let mut files = vec![file(format!("{}/botlib/src/lib.rs", cwd.display()), lines_total, lines_covered, 10)];
    if let Some(extra) = extra { files.push(file(format!("{}/{}", cwd.display(), extra), 100, 0, 0)); }
    json!({"data": [{"files": files}]})
}
fn expect(condition: bool, label: &str, failures: &mut usize) {
    if !condition { *failures += 1; println!("self-test FAILED: {label}"); }
}
fn make_config(text: &str) -> Result<Config, String> { Ok(Config { value: toml::from_str(text).map_err(|e| e.to_string())?, text: text.to_string() }) }
fn rejected_exclusion(config: &Config) -> bool { match parse_floors(config) { Ok(floors) => validate(config, &floors).is_err(), Err(_) => true } }
fn self_test() -> Result<bool, String> {
    let mut failures = 0usize;
    let config = make_config("[[exclusion]]\npath = \"bottest/src/web/\"\nreason = \"browser automation that needs a live Chrome\"\nissue = 2074\n\n[floors.botlib]\nlines = 50\nfunctions = 50\nbranches = 50\nenforce = true\n")?;
    let report_only = make_config("[floors.botlib]\nlines = 50\nfunctions = 50\nbranches = 50\n")?;
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let tmp = env::temp_dir().join(format!("check-coverage-selftest-{}-{stamp}", std::process::id()));
    fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let outcome = (|| -> Result<(), String> {
        let (good, bad, excluded, dropped) = (tmp.join("good.json"), tmp.join("bad.json"), tmp.join("excluded.json"), tmp.join("dropped.json"));
        let write_report = |path: &Path, report: Value| -> Result<(), String> {
            fs::write(path, serde_json::to_string(&report).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
        };
        write_report(&good, self_test_report(80, 100, None))?;
        write_report(&bad, self_test_report(20, 100, None))?;
        write_report(&excluded, self_test_report(80, 100, Some("bottest/src/web/browser.rs")))?;
        write_report(&dropped, self_test_report(60, 100, None))?;
        expect(check("botlib", &good, &config, None, None, false)? == 0, "coverage above the floor passes", &mut failures);
        expect(check("botlib", &bad, &config, None, None, false)? == 1, "coverage below an enforced floor fails", &mut failures);
        expect(check("botlib", &excluded, &config, None, None, false)? == 0, "excluded paths are dropped", &mut failures);
        let no_reason = make_config("[[exclusion]]\npath = \"bottest/src/web/\"\nissue = 2074\n\n[floors.botlib]\nlines = 50\nfunctions = 50\nbranches = 50\nenforce = true\n")?;
        expect(rejected_exclusion(&no_reason), "an exclusion without a reason is rejected", &mut failures);
        let whole_crate = make_config("[[exclusion]]\npath = \"botlib/src\"\nreason = \"not really a reason but long enough to pass\"\nissue = 2074\n\n[floors.botlib]\nlines = 50\nfunctions = 50\nbranches = 50\nenforce = true\n")?;
        expect(rejected_exclusion(&whole_crate), "a whole-crate exclusion is rejected", &mut failures);
        expect(check("botlib", &bad, &report_only, None, None, false)? == 0, "report-only mode never fails the job", &mut failures);
        let baseline_path = tmp.join("baseline.json");
        fs::write(&baseline_path, "{\"crates\": {\"botlib\": {\"lines\": 80.0, \"functions\": 100.0, \"branches\": 100.0}}}").map_err(|e| e.to_string())?;
        let baseline = load_baseline(&baseline_path)?;
        expect(check("botlib", &good, &config, Some(&baseline), None, false)? == 0, "coverage equal to the baseline passes", &mut failures);
        expect(check("botlib", &dropped, &config, Some(&baseline), None, false)? == 1, "a decrease against an enforced baseline fails even above the floor", &mut failures);
        expect(check("botlib", &dropped, &report_only, Some(&baseline), None, false)? == 0, "a report-only crate warns on a decrease instead of failing", &mut failures);
        let missing = load_baseline(&tmp.join("absent.json"))?;
        expect(check("botlib", &good, &config, Some(&missing), None, false)? == 1, "an enforced crate without a baseline entry fails", &mut failures);
        record_baseline(&baseline_path, "botlib", &summarize(&self_test_report(60, 100, None), &[])?)?;
        let stored = load_baseline(&baseline_path)?;
        expect(stored.get("botlib").and_then(|v| v.get("lines")).copied() == Some(80.0), "--record-baseline never lowers a stored value", &mut failures);
        record_baseline(&baseline_path, "botlib", &summarize(&self_test_report(95, 100, None), &[])?)?;
        let stored = load_baseline(&baseline_path)?;
        expect(stored.get("botlib").and_then(|v| v.get("lines")).copied() == Some(95.0), "--record-baseline raises the stored value", &mut failures);
        Ok(())
    })();
    let _ = fs::remove_dir_all(&tmp);
    outcome?;
    if failures > 0 { println!("self-test: {failures} failure(s)"); Ok(false) } else { println!("self-test: ok"); Ok(true) }
}
fn usage() -> &'static str {
    "usage: check-coverage [-h] [--config CONFIG] [--list-crates] [--crate CRATE]\n                      [--json JSON] [--baseline BASELINE] [--record-baseline] [--self-test]\n"
}
fn usage_error(message: &str) -> ExitCode {
    eprint!("{}", usage());
    eprintln!("check-coverage: error: {message}");
    ExitCode::from(2)
}
fn config_error(message: &str) -> ExitCode { eprintln!("error: {message}"); ExitCode::from(2) }
fn resolve(root: &Path, value: &str) -> PathBuf {
    let path = Path::new(value);
    if path.is_absolute() { path.to_path_buf() } else { root.join(path) }
}
fn need_value(flag: &str, args: &mut std::iter::Skip<env::Args>) -> Result<String, ExitCode> {
    args.next().ok_or_else(|| usage_error(&format!("argument {flag}: expected one argument")))
}
fn run() -> Result<ExitCode, String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let (mut config_arg, mut crate_arg, mut json_arg, mut baseline_arg): (Option<String>, Option<String>, Option<String>, Option<String>) = (None, None, None, None);
    let (mut list_crates_flag, mut record_baseline_flag, mut self_test_flag) = (false, false, false);
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "-h" || arg == "--help" {
            print!("{}", usage());
            println!("\nPer-crate coverage gate and ratchet (#2074, #2119)\n\noptions:\n  -h, --help         show this help message and exit\n  --config CONFIG    coverage-exclusions.toml\n  --list-crates      matrix crates, GitHub-output form\n  --crate CRATE      crate whose floor to enforce\n  --json JSON        cargo-llvm-cov JSON export for that crate\n  --baseline BASELINE  committed ratchet baseline (default: {DEFAULT_BASELINE})\n  --record-baseline  raise the baseline with this run instead of gating on it\n  --self-test        prove the gate logic");
            return Ok(ExitCode::SUCCESS);
        } else if arg == "--self-test" { self_test_flag = true;
        } else if arg == "--list-crates" { list_crates_flag = true;
        } else if arg == "--record-baseline" { record_baseline_flag = true;
        } else if arg == "--config" || arg == "--crate" || arg == "--json" || arg == "--baseline" {
            let value = match need_value(&arg, &mut args) { Ok(value) => value, Err(code) => return Ok(code) };
            match arg.as_str() {
                "--config" => config_arg = Some(value),
                "--crate" => crate_arg = Some(value),
                "--json" => json_arg = Some(value),
                _ => baseline_arg = Some(value),
            }
        } else if let Some((flag, value)) = arg.split_once('=').filter(|(flag, _)| matches!(*flag, "--config" | "--crate" | "--json" | "--baseline")) {
            let value = value.to_string();
            match flag {
                "--config" => config_arg = Some(value),
                "--crate" => crate_arg = Some(value),
                "--json" => json_arg = Some(value),
                _ => baseline_arg = Some(value),
            }
        } else { return Ok(usage_error(&format!("unrecognized arguments: {arg}"))); }
    }
    if self_test_flag { return Ok(if self_test()? { ExitCode::SUCCESS } else { ExitCode::FAILURE }); }
    let config_path = resolve(&root, config_arg.as_deref().unwrap_or(DEFAULT_CONFIG));
    let config = match load_config(&config_path) { Ok(config) => config, Err(error) => return Ok(config_error(&error)) };
    if list_crates_flag {
        return match list_crates(&config) {
            Ok(0) => Ok(ExitCode::SUCCESS),
            Ok(_) => Ok(ExitCode::FAILURE),
            Err(error) => Ok(config_error(&error)),
        };
    }
    let (Some(crate_name), Some(json_path)) = (crate_arg, json_arg) else {
        return Ok(usage_error("--crate and --json are required (or use --list-crates)"));
    };
    let baseline_path = resolve(&root, baseline_arg.as_deref().unwrap_or(DEFAULT_BASELINE));
    let baseline = match load_baseline(&baseline_path) { Ok(baseline) => baseline, Err(error) => return Ok(config_error(&error)) };
    match check(&crate_name, Path::new(&json_path), &config, Some(&baseline), Some(&baseline_path), record_baseline_flag) {
        Ok(0) => Ok(ExitCode::SUCCESS),
        Ok(_) => Ok(ExitCode::FAILURE),
        Err(error) => Ok(config_error(&error)),
    }
}
fn main() -> ExitCode {
    match run() { Ok(code) => code, Err(error) => { eprintln!("error: {error}"); ExitCode::FAILURE } }
}
