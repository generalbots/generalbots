use super::util::{
    json_i64, lexical_clean, normalize_long_equals, repo_root, take_value,
};
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_CRATES: [&str; 6] = [
    "botcore",
    "botlog",
    "botsettings",
    "botcoresecrets",
    "botsecurity-crypto",
    "botbasic_core",
];
const MAX_CRATES: usize = 32;
const RULES: [&str; 5] = ["unwrap", "expect", "panic", "unwrap_or_default", "allow"];
const SKIP_DIRS: [&str; 10] = [
    ".git",
    ".venv",
    "__pycache__",
    "node_modules",
    "target",
    "vendor",
    "work",
    "test",
    "tests",
    "testdata",
];
const SKIP_DIR_EXTRA: [&str; 1] = ["benches"];
const SKIP_FILE_STEMS: [&str; 2] = ["test", "tests"];

type Counts = BTreeMap<String, i64>;

fn is_skip_dir(name: &str) -> bool {
    SKIP_DIRS.contains(&name) || SKIP_DIR_EXTRA.contains(&name)
}

fn strip_comments(text: &str) -> String {
    let block = match Regex::new(r"(?s)/\*.*?\*/") {
        Ok(re) => re
            .replace_all(text, |caps: &regex::Captures<'_>| {
                let matched = caps.get(0).map(|m| m.as_str()).unwrap_or("");
                "\n".repeat(matched.matches('\n').count())
            })
            .to_string(),
        Err(_) => text.to_string(),
    };
    block
        .split('\n')
        .map(|line| line.split("//").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n")
}

fn strip_cfg_test(text: &str) -> String {
    let regex = match Regex::new(r"#\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]") {
        Ok(re) => re,
        Err(_) => return text.to_string(),
    };
    let mut pieces: Vec<String> = Vec::new();
    let mut pos = 0usize;
    let bytes = text.as_bytes();
    for matched in regex.find_iter(text) {
        let start = matched.start();
        if start < pos {
            continue;
        }
        let after = matched.end();
        let brace = text.get(after..).and_then(|rest| rest.find('{')).map(|i| after + i);
        let semi = text.get(after..).and_then(|rest| rest.find(';')).map(|i| after + i);
        let end = match (brace, semi) {
            (None, _) => semi.map(|s| s + 1).unwrap_or(after),
            (Some(b), Some(s)) if s < b => s + 1,
            (Some(b), _) => {
                let mut depth = 0usize;
                let mut result = text.len();
                let mut index = b;
                while index < bytes.len() {
                    if bytes[index] == b'{' {
                        depth += 1;
                    } else if bytes[index] == b'}' {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            result = index + 1;
                            break;
                        }
                    }
                    index += 1;
                }
                result
            }
        };
        pieces.push(text.get(pos..start).unwrap_or("").to_string());
        let removed = text.get(start..end).unwrap_or("");
        pieces.push("\n".repeat(removed.matches('\n').count()));
        pos = end;
    }
    pieces.push(text.get(pos..).unwrap_or("").to_string());
    pieces.join("")
}

fn count_text(text: &str) -> Counts {
    let cleaned = strip_cfg_test(&strip_comments(text));
    let patterns: [(&str, &str); 5] = [
        ("unwrap", r"\.unwrap\s*\("),
        ("expect", r"\.expect\s*\("),
        ("panic", r"\bpanic\s*!\s*\("),
        ("unwrap_or_default", r"\.unwrap_or_default\s*\("),
        ("allow", r"#\s*\[\s*allow\b"),
    ];
    let mut counts = Counts::new();
    for (rule, pattern) in patterns {
        let count = match Regex::new(pattern) {
            Ok(re) => re.find_iter(&cleaned).count() as i64,
            Err(_) => 0,
        };
        counts.insert(rule.to_string(), count);
    }
    counts
}

fn is_production_path(rel: &str) -> bool {
    let parts: Vec<&str> = rel.split('/').collect();
    if parts.is_empty() {
        return false;
    }
    for part in parts.iter().take(parts.len().saturating_sub(1)) {
        if ["tests", "test", "testdata", "benches"].contains(part) {
            return false;
        }
    }
    let name = match parts.last() {
        Some(name) => *name,
        None => return false,
    };
    let stem = Path::new(name)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| name.to_string());
    !SKIP_FILE_STEMS.contains(&stem.as_str())
        && !stem.ends_with("_test")
        && !stem.ends_with("_tests")
}

fn add_counts(total: &mut Counts, counts: &Counts) {
    for rule in RULES {
        let value = counts.get(rule).copied().unwrap_or(0);
        *total.entry(rule.to_string()).or_insert(0) += value;
    }
}

fn scan_file(path: &Path, root: &Path, counts: &mut Counts) {
    let relative = match path.strip_prefix(root) {
        Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
        Err(_) => path.to_string_lossy().to_string(),
    };
    if !is_production_path(&relative) {
        return;
    }
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!(
                "check-error-budget: cannot read {}: {}",
                relative, error
            );
            return;
        }
    };
    let text = String::from_utf8_lossy(&bytes);
    add_counts(counts, &count_text(&text));
}

fn walk_crate(dir: &Path, root: &Path, counts: &mut Counts) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    let mut files: Vec<PathBuf> = Vec::new();
    let mut dirs: Vec<(String, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.is_dir() {
            if !is_skip_dir(&name) {
                dirs.push((name, path));
            }
        } else {
            files.push(path);
        }
    }
    files.sort_by_key(|p| p.to_string_lossy().to_string());
    dirs.sort_by(|a, b| a.0.cmp(&b.0));
    for path in files {
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        if !name.ends_with(".rs") {
            continue;
        }
        scan_file(&path, root, counts);
    }
    for (_, path) in dirs {
        walk_crate(&path, root, counts);
    }
}

fn scan_crate(root: &Path, crate_name: &str) -> Counts {
    let mut counts = Counts::new();
    for rule in RULES {
        counts.insert(rule.to_string(), 0);
    }
    let base = root.join("botserver/crates").join(crate_name);
    if !base.is_dir() {
        eprintln!("check-error-budget: crate not found: {}", crate_name);
        return counts;
    }
    walk_crate(&base, root, &mut counts);
    counts
}

fn totals_of(report: &BTreeMap<String, Counts>) -> Counts {
    let mut totals = Counts::new();
    for rule in RULES {
        totals.insert(rule.to_string(), 0);
    }
    for counts in report.values() {
        add_counts(&mut totals, counts);
    }
    totals
}

fn grown_rules(current: &Counts, ceiling: &Value) -> Vec<String> {
    let mut grown = Vec::new();
    for rule in RULES {
        let cur = current.get(rule).copied().unwrap_or(0);
        let ceil = match ceiling.get(rule) {
            Some(v) => json_i64(v),
            None => 0,
        };
        if cur > ceil {
            grown.push(rule.to_string());
        }
    }
    grown
}

fn counts_to_value(counts: &Counts) -> Value {
    let mut map = Map::new();
    for (key, value) in counts {
        map.insert(key.clone(), Value::from(*value));
    }
    Value::Object(map)
}

fn write_json(path: &Path, payload: &Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(payload).map_err(|e| e.to_string())? + "\n";
    fs::write(path, text).map_err(|e| e.to_string())
}

fn load_json(path: &Path) -> Option<Value> {
    if !path.is_file() {
        return None;
    }
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!(
                "check-error-budget: cannot load {}: {}",
                path.display(),
                error
            );
            return None;
        }
    };
    match serde_json::from_str(&text) {
        Ok(value) => Some(value),
        Err(error) => {
            eprintln!(
                "check-error-budget: cannot load {}: {}",
                path.display(),
                error
            );
            None
        }
    }
}

fn clamp_baseline(current: &Value, previous: &Value) -> Value {
    let mut crates_map = Map::new();
    let current_crates = current.get("crates").and_then(Value::as_object);
    let prev_crates = previous.get("crates").and_then(Value::as_object);
    if let Some(current_crates) = current_crates {
        for (crate_name, counts) in current_crates {
            let prev = prev_crates
                .and_then(|m| m.get(crate_name))
                .unwrap_or(counts);
            let mut entry = Map::new();
            for rule in RULES {
                let cur = counts.get(rule).map(json_i64).unwrap_or(0);
                let prev_value = match prev.get(rule) {
                    Some(v) => json_i64(v),
                    None => cur,
                };
                entry.insert(rule.to_string(), Value::from(cur.min(prev_value)));
            }
            crates_map.insert(crate_name.clone(), Value::Object(entry));
        }
    }
    let mut totals_map = Map::new();
    let current_totals = current.get("totals");
    let prev_totals = previous.get("totals");
    for rule in RULES {
        let cur = current_totals
            .and_then(|t| t.get(rule))
            .map(json_i64)
            .unwrap_or(0);
        let prev_value = prev_totals
            .and_then(|t| t.get(rule))
            .map(json_i64)
            .unwrap_or(cur);
        totals_map.insert(rule.to_string(), Value::from(cur.min(prev_value)));
    }
    json!({
        "schema": 1,
        "crates": Value::Object(crates_map),
        "totals": Value::Object(totals_map),
    })
}

fn self_test() -> i32 {
    let sample = concat!(
        "fn ok() { let _ = value.unwrap(); }\n",
        "fn bad() { value.expect(\"x\"); panic!(\"x\"); }\n",
        "fn d() { let _ = opt.unwrap_or_default(); #[allow(dead_code)] fn z() {} }\n",
        "#[cfg(test)]\nmod hidden { fn t() { value.unwrap(); } }\n",
        "// value.expect(\"comment\");\n"
    );
    let got = count_text(sample);
    let mut expected = Counts::new();
    for (rule, value) in [
        ("unwrap", 1),
        ("expect", 1),
        ("panic", 1),
        ("unwrap_or_default", 1),
        ("allow", 1),
    ] {
        expected.insert(rule.to_string(), value);
    }
    if got != expected {
        let got_text = got
            .iter()
            .map(|(k, v)| format!("\"{}\": {}", k, v))
            .collect::<Vec<_>>()
            .join(", ");
        let exp_text = expected
            .iter()
            .map(|(k, v)| format!("\"{}\": {}", k, v))
            .collect::<Vec<_>>()
            .join(", ");
        println!(
            "check-error-budget self-test FAIL: {{{}}} != {{{}}}",
            got_text, exp_text
        );
        return 1;
    }
    let mut current = Counts::new();
    let mut ceiling = Counts::new();
    for rule in RULES {
        current.insert(rule.to_string(), if rule == "unwrap" { 2 } else { 0 });
        ceiling.insert(rule.to_string(), if rule == "unwrap" { 1 } else { 0 });
    }
    let ceiling_value = counts_to_value(&ceiling);
    if grown_rules(&current, &ceiling_value) != vec!["unwrap".to_string()] {
        println!("check-error-budget self-test FAIL: growth not detected");
        return 1;
    }
    println!("check-error-budget self-test OK (counting, cfg(test) strip, growth)");
    0
}

fn summary(counts: &Counts) -> String {
    RULES
        .iter()
        .map(|rule| format!("{}={}", rule, counts.get(*rule).copied().unwrap_or(0)))
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn check_error_budget_main(raw_args: Vec<String>) -> i32 {
    let args = normalize_long_equals(raw_args);
    let mut crates: Vec<String> = DEFAULT_CRATES.iter().map(|s| s.to_string()).collect();
    let mut out_dir = PathBuf::from("/tmp/opencode/error-budget");
    let mut max_crates: i64 = MAX_CRATES as i64;
    let mut update_baseline = false;
    let mut self_test_flag = false;
    let mut i = 0usize;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--update-baseline" => update_baseline = true,
            "--self-test" => self_test_flag = true,
            "--crates" => {
                let mut values: Vec<String> = Vec::new();
                while let Some(next) = args.get(i + 1) {
                    if next.starts_with('-') {
                        break;
                    }
                    i += 1;
                    values.push(next.clone());
                }
                if values.is_empty() {
                    eprintln!("check-error-budget.py: error: argument --crates: expected at least one argument");
                    return 2;
                }
                crates = values;
            }
            "--out-dir" => match take_value(&args, &mut i, arg) {
                Ok(v) => out_dir = PathBuf::from(v),
                Err(msg) => { eprintln!("check-error-budget.py: error: {}", msg); return 2; }
            },
            "--max-crates" => match take_value(&args, &mut i, arg) {
                Ok(v) => match v.parse::<i64>() {
                    Ok(n) => max_crates = n,
                    Err(_) => {
                        eprintln!("check-error-budget.py: error: argument --max-crates: invalid int value: '{}'", v);
                        return 2;
                    }
                },
                Err(msg) => { eprintln!("check-error-budget.py: error: {}", msg); return 2; }
            },
            _ => {
                eprintln!("check-error-budget.py: error: unrecognized arguments: {}", arg);
                return 2;
            }
        }
        i += 1;
    }
    if self_test_flag {
        return self_test();
    }
    let root = match env::var("GB_ERROR_BUDGET_ROOT") {
        Ok(value) if !value.is_empty() => {
            let path = PathBuf::from(value);
            if path.is_absolute() {
                lexical_clean(&path)
            } else {
                match env::current_dir() {
                    Ok(cwd) => lexical_clean(&cwd.join(path)),
                    Err(_) => path,
                }
            }
        }
        _ => repo_root(),
    };
    let unique: BTreeSet<String> = crates.into_iter().collect();
    let crates: Vec<String> = unique.into_iter().collect();
    if crates.is_empty() || crates.len() as i64 > max_crates {
        eprintln!(
            "check-error-budget: crate count must be 1..{}",
            max_crates
        );
        return 2;
    }
    let mut per_crate: BTreeMap<String, Counts> = BTreeMap::new();
    for crate_name in &crates {
        per_crate.insert(crate_name.clone(), scan_crate(&root, crate_name));
    }
    let totals = totals_of(&per_crate);
    let mut crates_value = Map::new();
    for (name, counts) in &per_crate {
        crates_value.insert(name.clone(), counts_to_value(counts));
    }
    let report = json!({
        "schema": 1,
        "crates": Value::Object(crates_value),
        "totals": counts_to_value(&totals),
    });
    if let Err(error) = fs::create_dir_all(&out_dir) {
        eprintln!("check-error-budget: cannot create {}: {}", out_dir.display(), error);
        return 1;
    }
    let report_path = out_dir.join("error-budget-report.json");
    let baseline_path = out_dir.join("error-budget-baseline.json");
    if let Err(error) = write_json(&report_path, &report) {
        eprintln!("check-error-budget: cannot write {}: {}", report_path.display(), error);
        return 1;
    }
    let baseline = load_json(&baseline_path);
    if baseline.is_none() || update_baseline {
        let verb = if baseline.is_none() { "created" } else { "updated" };
        let baseline_value = match baseline {
            None => report.clone(),
            Some(previous) => clamp_baseline(&report, &previous),
        };
        if let Err(error) = write_json(&baseline_path, &baseline_value) {
            eprintln!("check-error-budget: cannot write {}: {}", baseline_path.display(), error);
            return 1;
        }
        println!(
            "check-error-budget: baseline {} at {}",
            verb,
            baseline_path.display()
        );
        println!("check-error-budget: {}", summary(&totals));
        return 0;
    }
    let baseline_value = match baseline {
        Some(value) => value,
        None => Value::Null,
    };
    let baseline_totals = baseline_value.get("totals").cloned().unwrap_or(json!({}));
    let grown = grown_rules(&totals, &baseline_totals);
    let summary_text = summary(&totals);
    if !grown.is_empty() {
        let details: Vec<String> = grown
            .iter()
            .map(|rule| {
                let cur = totals.get(rule).copied().unwrap_or(0);
                let ceil = baseline_totals
                    .get(rule)
                    .map(json_i64)
                    .unwrap_or(0);
                format!("{} {} > {}", rule, cur, ceil)
            })
            .collect();
        println!(
            "check-error-budget: FAIL — {}; regression: {}",
            summary_text,
            details.join(", ")
        );
        return 1;
    }
    println!(
        "check-error-budget: OK — {} (at/below baseline)",
        summary_text
    );
    0
}
