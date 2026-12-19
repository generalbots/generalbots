//! Blocking clippy baseline gate for Rust error-handling debt (issue #2543).
//!
//! Port of `scripts/check_clippy_baseline.py`. Parses cargo clippy JSON
//! diagnostics, keeps only the three tracked lints in non-test production files
//! under `botserver/src` and `botserver/crates`, and fails when a count grows
//! against the `[clippy]` table in `botserver/clippy-baseline.toml`.
//!
//! Usage:
//!     check-clippy-baseline
//!     check-clippy-baseline /tmp/clippy.json
//!     check-clippy-baseline --update /tmp/clippy.json
//!     check-clippy-baseline --self-test
//!
//! Environment:
//!     GB_RATCHET_ROOT   repository root override
//!
//! Exit codes: 0 = at/below baseline, 1 = growth, 2 = usage/baseline/IO error.

use regex::Regex;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

const SCOPE_PREFIXES: [&str; 2] = ["botserver/src/", "botserver/crates/"];
const SKIP_PARTS: [&str; 4] = ["test", "tests", "testdata", "benches"];
const SKIP_STEMS: [&str; 2] = ["test", "tests"];
const LINT_KEYS: [&str; 3] = ["unwrap_used", "expect_used", "panic"];

fn tracked_key(code: &str) -> Option<&'static str> {
    match code {
        "clippy::unwrap_used" => Some("unwrap_used"),
        "clippy::expect_used" => Some("expect_used"),
        "clippy::panic" => Some("panic"),
        _ => None,
    }
}

fn lexical_normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    // At filesystem root: nothing above it.
                }
            }
            Component::RootDir | Component::Prefix(_) => out.push(comp.as_os_str()),
            Component::Normal(part) => out.push(part),
        }
    }
    out
}

fn clean_absolute(path: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        match env::current_dir() {
            Ok(cwd) => cwd.join(path),
            Err(_) => path.to_path_buf(),
        }
    };
    lexical_normalize(&absolute)
}

fn repo_root() -> PathBuf {
    match env::var_os("GB_RATCHET_ROOT") {
        Some(value) if !value.is_empty() => clean_absolute(Path::new(&value)),
        _ => {
            let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
            clean_absolute(&manifest.join("../.."))
        }
    }
}

fn relative_path(base: &Path, target: &Path) -> String {
    let base = clean_absolute(base);
    let target = clean_absolute(target);
    let base_parts: Vec<_> = base.components().collect();
    let target_parts: Vec<_> = target.components().collect();
    let mut common = 0;
    while common < base_parts.len()
        && common < target_parts.len()
        && base_parts[common] == target_parts[common]
    {
        common += 1;
    }
    let mut pieces: Vec<String> = Vec::new();
    for _ in common..base_parts.len() {
        pieces.push("..".to_string());
    }
    for part in target_parts.iter().skip(common) {
        pieces.push(part.as_os_str().to_string_lossy().into_owned());
    }
    if pieces.is_empty() {
        ".".to_string()
    } else {
        pieces.join("/")
    }
}

fn relative_path_string(base: &Path, target: &str) -> String {
    relative_path(base, Path::new(target))
}

fn normpath_posix(input: &str) -> String {
    let replaced = input.replace('\\', "/");
    let absolute = replaced.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for part in replaced.split('/') {
        match part {
            "" | "." => {}
            ".." => match parts.last() {
                Some(last) if *last != ".." => {
                    parts.pop();
                }
                _ => {
                    if !absolute {
                        parts.push("..");
                    }
                }
            },
            other => parts.push(other),
        }
    }
    let joined = parts.join("/");
    if absolute {
        format!("/{joined}")
    } else if joined.is_empty() {
        ".".to_string()
    } else {
        joined
    }
}

fn normalize_rel(file_name: &str, root: &Path) -> String {
    let rel = if Path::new(file_name).is_absolute() {
        relative_path_string(root, file_name)
    } else {
        file_name.to_string()
    };
    normpath_posix(&rel)
}

fn splitext_stem(name: &str) -> &str {
    match name.rfind('.') {
        Some(index) if index > 0 => &name[..index],
        _ => name,
    }
}

fn is_scoped_production(rel: &str) -> bool {
    if !SCOPE_PREFIXES
        .iter()
        .any(|prefix| rel.starts_with(prefix))
    {
        return false;
    }
    if !rel.ends_with(".rs") {
        return false;
    }
    let parts: Vec<&str> = rel.split('/').collect();
    let Some((last, dirs)) = parts.split_last() else {
        return false;
    };
    if dirs.iter().any(|part| SKIP_PARTS.contains(part)) {
        return false;
    }
    let stem = splitext_stem(last);
    if SKIP_STEMS.contains(&stem) || stem.ends_with("_test") || stem.ends_with("_tests") {
        return false;
    }
    true
}

fn zero_counts() -> BTreeMap<String, i64> {
    let mut counts = BTreeMap::new();
    for key in LINT_KEYS {
        counts.insert(key.to_string(), 0);
    }
    counts
}

fn count_value(counts: &BTreeMap<String, i64>, key: &str) -> i64 {
    counts.get(key).copied().unwrap_or(0)
}

fn count_diagnostics(lines: &[String], root: &Path) -> BTreeMap<String, i64> {
    let mut counts = zero_counts();
    for raw in lines {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let record: Value = match serde_json::from_str(line) {
            Ok(record) => record,
            Err(_) => continue,
        };
        let Some(object) = record.as_object() else {
            continue;
        };
        if object.get("reason").and_then(Value::as_str) != Some("compiler-message") {
            continue;
        }
        let message = match object.get("message") {
            Some(Value::Object(message)) => message,
            _ => continue,
        };
        let code = match message.get("code") {
            Some(Value::Object(code)) => code,
            _ => continue,
        };
        let code_name = match code.get("code").and_then(Value::as_str) {
            Some(name) => name,
            None => continue,
        };
        let Some(key) = tracked_key(code_name) else {
            continue;
        };
        let spans = match message.get("spans") {
            Some(Value::Array(spans)) if !spans.is_empty() => spans,
            _ => continue,
        };
        let Some(first) = spans.first() else {
            continue;
        };
        let Some(first_object) = first.as_object() else {
            continue;
        };
        let Some(file_name) = first_object.get("file_name").and_then(Value::as_str) else {
            continue;
        };
        if is_scoped_production(&normalize_rel(file_name, root)) {
            if let Some(value) = counts.get_mut(key) {
                *value += 1;
            }
        }
    }
    counts
}

fn growth(current: &BTreeMap<String, i64>, ceilings: &BTreeMap<String, i64>) -> Vec<String> {
    LINT_KEYS
        .iter()
        .filter(|key| count_value(current, key) > count_value(ceilings, key))
        .map(|key| (*key).to_string())
        .collect()
}

fn load_baseline(path: &Path) -> Option<BTreeMap<String, i64>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!(
                "check_clippy_baseline: cannot load baseline {}: {error}",
                path.display()
            );
            return None;
        }
    };
    let text = match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(error) => {
            eprintln!(
                "check_clippy_baseline: cannot load baseline {}: {error}",
                path.display()
            );
            return None;
        }
    };
    let data: toml::Value = match toml::from_str(&text) {
        Ok(data) => data,
        Err(error) => {
            eprintln!(
                "check_clippy_baseline: cannot load baseline {}: {error}",
                path.display()
            );
            return None;
        }
    };
    let Some(section) = data.get("clippy").and_then(toml::Value::as_table) else {
        eprintln!(
            "check_clippy_baseline: baseline {} has no [clippy] table",
            path.display()
        );
        return None;
    };
    let mut ceilings: BTreeMap<String, i64> = BTreeMap::new();
    for key in LINT_KEYS {
        let value = match section.get(key) {
            Some(toml::Value::Integer(value)) if *value >= 0 => *value,
            _ => {
                eprintln!(
                    "check_clippy_baseline: baseline {} needs a non-negative integer clippy.{key}",
                    path.display()
                );
                return None;
            }
        };
        ceilings.insert(key.to_string(), value);
    }
    Some(ceilings)
}

fn update_baseline(path: &Path, counts: &BTreeMap<String, i64>) -> bool {
    let raw = match fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(error) => {
            eprintln!(
                "check_clippy_baseline: cannot read baseline {}: {error}",
                path.display()
            );
            return false;
        }
    };
    let value_re = match Regex::new(
        r"^(\s*(unwrap_used|expect_used|panic)\s*=\s*)\d+(\s*(?:#.*)?)$",
    ) {
        Ok(regex) => regex,
        Err(error) => {
            eprintln!("check_clippy_baseline: cannot build baseline regex: {error}");
            return false;
        }
    };
    let mut in_section = false;
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut out: Vec<String> = Vec::new();
    for line in raw.split('\n') {
        let stripped = line.trim();
        if stripped.starts_with('[') && stripped.ends_with(']') {
            in_section = stripped == "[clippy]";
            out.push(line.to_string());
            continue;
        }
        if in_section {
            if let Some(caps) = value_re.captures(line) {
                let key = caps.get(2).map(|m| m.as_str()).unwrap_or("");
                if let Some(count) = counts.get(key) {
                    let prefix = caps.get(1).map(|m| m.as_str()).unwrap_or("");
                    let suffix = caps.get(3).map(|m| m.as_str()).unwrap_or("");
                    out.push(format!("{prefix}{count}{suffix}"));
                    seen.insert(key.to_string());
                    continue;
                }
            }
        }
        out.push(line.to_string());
    }
    let missing: Vec<&str> = LINT_KEYS
        .iter()
        .filter(|key| !seen.contains(**key))
        .copied()
        .collect();
    if !missing.is_empty() {
        eprintln!(
            "check_clippy_baseline: [clippy] in {} is missing: {}",
            path.display(),
            missing.join(", ")
        );
        return false;
    }
    if let Err(error) = fs::write(path, out.join("\n")) {
        eprintln!(
            "check_clippy_baseline: cannot write baseline {}: {error}",
            path.display()
        );
        return false;
    }
    true
}

fn synthetic(code: &str, file_name: &str) -> String {
    json!({
        "reason": "compiler-message",
        "message": {
            "message": "synthetic diagnostic",
            "code": {"code": code},
            "level": "warning",
            "spans": [{"file_name": file_name, "line": 1, "column": 1}],
        },
    })
    .to_string()
}

fn has_clippy_payload(lines: &[String]) -> bool {
    for line in lines {
        let record: Value = match serde_json::from_str(line) {
            Ok(record) => record,
            Err(_) => continue,
        };
        if let Some(object) = record.as_object() {
            if let Some(reason) = object.get("reason").and_then(Value::as_str) {
                if reason == "compiler-artifact"
                    || reason == "compiler-message"
                    || reason == "build-finished"
                {
                    return true;
                }
            }
        }
    }
    false
}

fn self_test() -> u8 {
    let mut failures: Vec<String> = Vec::new();
    let mut checks: Vec<String> = Vec::new();
    let mut check = |name: &str, condition: bool| {
        checks.push(name.to_string());
        if condition {
            println!("  ok: {name}");
        } else {
            println!("  FAIL: {name}");
            failures.push(name.to_string());
        }
    };

    let root = repo_root();
    let absolute_d = root
        .join("botserver")
        .join("src")
        .join("d.rs")
        .to_string_lossy()
        .into_owned();
    let lines: Vec<String> = vec![
        synthetic("clippy::unwrap_used", "botserver/src/a.rs"),
        synthetic("clippy::unwrap_used", "botserver/crates/b/src/c.rs"),
        synthetic("clippy::unwrap_used", &absolute_d),
        synthetic("clippy::expect_used", "botserver/src/a.rs"),
        synthetic("clippy::panic", "botserver/crates/b/src/c.rs"),
        synthetic("clippy::unwrap_used", "botserver/crates/b/tests/it.rs"),
        synthetic("clippy::unwrap_used", "botserver/src/a_test.rs"),
        synthetic("clippy::unwrap_used", "botui/src/main.rs"),
        json!({"reason": "compiler-artifact", "message": {}}).to_string(),
        "not json at all".to_string(),
    ];
    let mut expected: BTreeMap<String, i64> = zero_counts();
    expected.insert("unwrap_used".to_string(), 3);
    expected.insert("expect_used".to_string(), 1);
    expected.insert("panic".to_string(), 1);
    let counts = count_diagnostics(&lines, &root);
    let counts_label = format!(
        "{{'unwrap_used': {}, 'expect_used': {}, 'panic': {}}}",
        count_value(&counts, "unwrap_used"),
        count_value(&counts, "expect_used"),
        count_value(&counts, "panic")
    );
    check(
        &format!("synthetic diagnostic counts {counts_label}"),
        counts == expected,
    );
    check(
        "test paths and out-of-scope files are excluded",
        !is_scoped_production("botserver/crates/b/tests/it.rs")
            && !is_scoped_production("botserver/src/a_test.rs")
            && is_scoped_production("botserver/src/a.rs"),
    );
    check(
        "./ and ..-prefixed scoped paths are normalized into scope (no fail-open)",
        is_scoped_production(&normalize_rel("./botserver/src/a.rs", &root))
            && is_scoped_production(&normalize_rel("botserver/src/../src/a.rs", &root))
            && !is_scoped_production(&normalize_rel("../outside/elsewhere.rs", &root)),
    );
    check("empty clippy JSON is not a PASS", !has_clippy_payload(&[]));
    check(
        "a real clippy compiler-message payload is accepted",
        has_clippy_payload(&[
            "{\"reason\":\"compiler-message\",\"message\":{}}".to_string()
        ]),
    );
    check(
        "equal counts are not growth",
        growth(&expected.clone(), &expected).is_empty(),
    );
    let mut lowered = expected.clone();
    lowered.insert("panic".to_string(), 0);
    check(
        "lower count is not growth",
        growth(&lowered, &expected).is_empty(),
    );
    let mut raised = expected.clone();
    raised.insert("expect_used".to_string(), 2);
    check(
        "raised count is growth",
        growth(&raised, &expected) == vec!["expect_used".to_string()],
    );
    if !failures.is_empty() {
        println!(
            "check_clippy_baseline: self-test FAIL — {} check(s)",
            failures.len()
        );
        return 1;
    }
    println!(
        "check_clippy_baseline: self-test OK — {} checks passed",
        checks.len()
    );
    0
}

struct Args {
    json_path: String,
    baseline: PathBuf,
    update: bool,
    self_test: bool,
}

fn usage(program: &str) -> String {
    format!(
        "usage: {program} [-h] [--baseline BASELINE] [--update] [--self-test] [json_path]\n\nClippy error-handling baseline gate (#2543)"
    )
}

fn parse_args(default_baseline: PathBuf) -> Result<Args, String> {
    let raw: Vec<String> = env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let program = env::args_os()
        .next()
        .map(|arg| arg.to_string_lossy().into_owned())
        .unwrap_or_else(|| "check-clippy-baseline".to_string());
    let mut parsed = Args {
        json_path: "-".to_string(),
        baseline: default_baseline,
        update: false,
        self_test: false,
    };
    let mut saw_positional = false;
    let mut index = 0;
    while index < raw.len() {
        let arg = &raw[index];
        if arg == "-h" || arg == "--help" {
            println!("{}", usage(&program));
            std::process::exit(0);
        } else if arg == "--update" {
            parsed.update = true;
        } else if arg == "--self-test" {
            parsed.self_test = true;
        } else if arg == "--baseline" {
            index += 1;
            match raw.get(index) {
                Some(value) => parsed.baseline = PathBuf::from(value),
                None => {
                    eprintln!("{}", usage(&program));
                    eprintln!("{program}: error: argument --baseline: expected one argument");
                    return Err(String::new());
                }
            }
        } else if let Some(value) = arg.strip_prefix("--baseline=") {
            parsed.baseline = PathBuf::from(value);
        } else if arg.starts_with('-') && arg != "-" {
            eprintln!("{}", usage(&program));
            eprintln!("{program}: error: unrecognized arguments: {arg}");
            return Err(String::new());
        } else if saw_positional {
            eprintln!("{}", usage(&program));
            eprintln!("{program}: error: unrecognized arguments: {arg}");
            return Err(String::new());
        } else {
            parsed.json_path = arg.clone();
            saw_positional = true;
        }
        index += 1;
    }
    Ok(parsed)
}

fn run() -> u8 {
    let root = repo_root();
    let default_baseline = root.join("botserver").join("clippy-baseline.toml");
    let args = match parse_args(default_baseline) {
        Ok(args) => args,
        Err(_) => return 2,
    };
    if args.self_test {
        return self_test();
    }

    let lines: Vec<String> = if args.json_path == "-" {
        let mut bytes = Vec::new();
        if let Err(error) = std::io::stdin().read_to_end(&mut bytes) {
            eprintln!("check_clippy_baseline: cannot read -: {error}");
            return 2;
        }
        let text = String::from_utf8_lossy(&bytes);
        text.lines().map(String::from).collect()
    } else {
        match fs::read(&args.json_path) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes);
                text.lines().map(String::from).collect()
            }
            Err(error) => {
                eprintln!(
                    "check_clippy_baseline: cannot read {}: {error}",
                    args.json_path
                );
                return 2;
            }
        }
    };

    if !has_clippy_payload(&lines) {
        eprintln!(
            "check_clippy_baseline: FAIL — no clippy JSON payload; a failed or missing clippy run cannot be reported as PASS"
        );
        return 2;
    }

    let counts = count_diagnostics(&lines, &root);
    let ceilings = match load_baseline(&args.baseline) {
        Some(ceilings) => ceilings,
        None => return 2,
    };
    let rel = relative_path(&root, &args.baseline);

    if args.update {
        let grown = growth(&counts, &ceilings);
        if !grown.is_empty() {
            for key in &grown {
                println!(
                    "check_clippy_baseline: refusing to raise {key} ({} > baseline {}); fix the growth first",
                    count_value(&counts, key),
                    count_value(&ceilings, key)
                );
            }
            return 1;
        }
        if !update_baseline(&args.baseline, &counts) {
            return 2;
        }
        let summary: Vec<String> = LINT_KEYS
            .iter()
            .map(|key| {
                format!(
                    "{key}: {}->{}",
                    count_value(&ceilings, key),
                    count_value(&counts, key)
                )
            })
            .collect();
        println!(
            "check_clippy_baseline: baseline written to {rel} ({})",
            summary.join(", ")
        );
        return 0;
    }

    let grown = growth(&counts, &ceilings);
    if !grown.is_empty() {
        println!(
            "check_clippy_baseline: FAIL — {} lint(s) grew against {rel}:",
            grown.len()
        );
        for key in &grown {
            let current = count_value(&counts, key);
            let ceiling = count_value(&ceilings, key);
            println!(
                "- {key}: {current} > baseline {ceiling} (+{})",
                current - ceiling
            );
        }
        println!("  remediation: propagate with ? / typed errors; never add #[allow]");
        return 1;
    }

    let drops: Vec<String> = LINT_KEYS
        .iter()
        .filter(|key| count_value(&counts, key) < count_value(&ceilings, key))
        .map(|key| {
            format!(
                "{key}: {} < {}",
                count_value(&counts, key),
                count_value(&ceilings, key)
            )
        })
        .collect();
    let summary: Vec<String> = LINT_KEYS
        .iter()
        .map(|key| format!("{key}={}", count_value(&counts, key)))
        .collect();
    println!(
        "check_clippy_baseline: OK — {} at/below {rel}",
        summary.join(", ")
    );
    for line in drops {
        println!("  note: {line} — lower it with --update (counts only move down)");
    }
    0
}

fn main() -> ExitCode {
    ExitCode::from(run())
}
