use regex::Regex;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub const DEFAULT_TIMEOUT: u64 = 120000;
pub const BROWSER_TIMEOUT: u64 = 180000;
pub const EXIT_OK: i32 = 0;
pub const EXIT_ASSERTION: i32 = 1;
pub const EXIT_LAUNCH: i32 = 2;
pub const EXIT_HARNESS: i32 = 3;
pub const EXIT_SKIP: i32 = 4;
pub const NO_BROWSER_CODES: &[&str] = &["CDP_ENDPOINT_UNREACHABLE", "CDP_NOT_BROWSER"];
pub const BROWSER_CONTRACTS: &[&str] = &["office_save_close.cjs", "meet_invites.cjs"];
pub const SHARED_HARNESSES: &[&str] = &["3379_close_all_test.js", "3422_3423_shared_ui_test.js"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    pub only: Option<Vec<String>>,
    pub label: String,
    pub json: String,
    pub timeout: u64,
    pub with_app_contract: bool,
    pub require_all: bool,
    pub keep: bool,
    pub help: bool,
}

pub fn parse_args(argv: &[String], env: &HashMap<String, String>) -> Options {
    let mut opts = Options {
        only: None,
        label: env.get("GB_SUITE_LABEL").cloned().unwrap_or_default(),
        json: env.get("GB_SUITE_REPORT").cloned().unwrap_or_default(),
        timeout: 0,
        with_app_contract: env.get("GB_SUITE_APP_CONTRACT").map(String::as_str) == Some("1"),
        require_all: false,
        keep: false,
        help: false,
    };
    let mut i = 0;
    while i < argv.len() {
        let arg = argv[i].as_str();
        i += 1;
        match arg {
            "--only" => {
                let raw = argv.get(i).cloned().unwrap_or_default();
                i += 1;
                let list: Vec<String> = raw
                    .split(',')
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect();
                opts.only = Some(list);
            }
            "--label" => {
                opts.label = argv.get(i).cloned().unwrap_or_default();
                i += 1;
            }
            "--json" => {
                opts.json = argv.get(i).cloned().unwrap_or_default();
                i += 1;
            }
            "--timeout" => {
                let raw = argv.get(i).cloned().unwrap_or_default();
                i += 1;
                opts.timeout = raw.parse::<u64>().unwrap_or(0);
            }
            "--with-app-contract" => opts.with_app_contract = true,
            "--require-all" => opts.require_all = true,
            "--keep" => opts.keep = true,
            "--help" | "-h" => opts.help = true,
            _ => {}
        }
    }
    opts
}

pub fn branch_label(opts_label: &str, git_branch: Option<&str>) -> String {
    if !opts_label.is_empty() {
        return opts_label.to_string();
    }
    match git_branch {
        Some(branch) => branch.trim().to_string(),
        None => "working-tree".to_string(),
    }
}

#[derive(Clone, Debug)]
pub struct Record {
    pub category: String,
    pub file: String,
    pub abs: PathBuf,
    pub cwd: PathBuf,
    pub missing: bool,
}

fn sorted_entries(dir: &Path) -> Vec<String> {
    let Ok(read) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = read
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort();
    names
}

pub fn discover(
    tests_dir: &Path,
    suite_tests_dir: &Path,
    opts: &Options,
) -> Vec<Record> {
    let mut records = Vec::new();
    for name in sorted_entries(tests_dir) {
        if name.ends_with(".test.js") {
            records.push(Record {
                category: "node".to_string(),
                abs: tests_dir.join(&name),
                cwd: tests_dir.to_path_buf(),
                file: name,
                missing: false,
            });
        }
    }
    for name in sorted_entries(tests_dir) {
        if name.ends_with(".cjs") && name != "run_suite_baseline.cjs" {
            records.push(Record {
                category: "browser".to_string(),
                abs: tests_dir.join(&name),
                cwd: tests_dir.to_path_buf(),
                file: name,
                missing: false,
            });
        }
    }
    for name in SHARED_HARNESSES {
        let abs = suite_tests_dir.join(name);
        records.push(Record {
            category: "shared-ui".to_string(),
            file: (*name).to_string(),
            missing: !abs.exists(),
            abs,
            cwd: suite_tests_dir.to_path_buf(),
        });
    }
    match &opts.only {
        None => records,
        Some(only) => records
            .into_iter()
            .filter(|record| only.contains(&record.category))
            .collect(),
    }
}

fn slugify(file: &str) -> String {
    let mut out = String::new();
    let mut in_invalid = false;
    for ch in file.chars() {
        let valid = ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-');
        if valid {
            out.push(ch);
            in_invalid = false;
        } else if !in_invalid {
            out.push('-');
            in_invalid = true;
        }
    }
    out
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub struct Isolated {
    pub dir: PathBuf,
    pub env: HashMap<String, String>,
}

pub fn isolate(record: &Record, base_dir: &Path, base_env: &HashMap<String, String>) -> Isolated {
    let slug = slugify(&record.file);
    let n = TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = base_dir.join(format!("{slug}-{}-{n}", std::process::id()));
    fs::create_dir_all(&dir).ok();
    let mut env = base_env.clone();
    for (name, key) in [
        ("home", "HOME"),
        ("tmp", "TMPDIR"),
        ("cache", "XDG_CACHE_HOME"),
        ("config", "XDG_CONFIG_HOME"),
        ("data", "XDG_DATA_HOME"),
    ] {
        let target = dir.join(name);
        fs::create_dir_all(&target).ok();
        env.insert(key.to_string(), target.to_string_lossy().to_string());
    }
    env.insert("GB_SUITE_ISOLATED".to_string(), "1".to_string());
    env.insert("GB_SUITE_TEST".to_string(), record.file.clone());
    Isolated { dir, env }
}

#[derive(Clone, Default)]
pub struct StubResult {
    pub status: Option<i32>,
    pub error_code: Option<String>,
    pub signal: Option<String>,
    pub stdout: String,
    pub stderr: String,
}

pub fn classify(record: &Record, result: &StubResult) -> String {
    let timed_out = result.error_code.as_deref() == Some("ETIMEDOUT")
        || result.signal.as_deref() == Some("SIGTERM");
    if timed_out {
        return "timeout".to_string();
    }
    if result.status == Some(0) {
        return "passed".to_string();
    }
    if result.status == Some(EXIT_SKIP) {
        return "skipped".to_string();
    }
    if record.category == "browser" {
        if result.status == Some(EXIT_LAUNCH) {
            return "launch-failure".to_string();
        }
        let output = format!("{}{}", result.stderr, result.stdout);
        if let Ok(re) = Regex::new(r"LAUNCH-FAIL|CDP_ENDPOINT_|CDP_NOT_BROWSER") {
            if re.is_match(&output) {
                return "launch-failure".to_string();
            }
        }
    }
    "failed".to_string()
}

pub fn browser_no_browser(code: &str) -> bool {
    NO_BROWSER_CODES.contains(&code)
}

pub fn browser_blocked_entry(
    file: &str,
    browser_info: &(bool, String, String),
) -> Option<(&'static str, String)> {
    let (ok, code, message) = browser_info;
    if *ok {
        return None;
    }
    if browser_no_browser(code) {
        Some((
            "skipped",
            format!("SKIP {file}: no Chrome/Firefox DevTools browser ({code})"),
        ))
    } else {
        Some((
            "launch-failure",
            format!("LAUNCH-FAIL {code}: {message}"),
        ))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub passed: usize,
    pub failed: usize,
    pub launch_failure: usize,
    pub timeout: usize,
    pub missing: usize,
    pub static_failure: usize,
    pub skipped: usize,
}

impl Totals {
    pub fn add(&mut self, status: &str) {
        match status {
            "passed" => self.passed += 1,
            "failed" => self.failed += 1,
            "launch-failure" => self.launch_failure += 1,
            "timeout" => self.timeout += 1,
            "missing" => self.missing += 1,
            "static-failure" => self.static_failure += 1,
            "skipped" => self.skipped += 1,
            _ => {}
        }
    }

}

pub fn totals(statuses: &[&str]) -> Totals {
    let mut out = Totals::default();
    for status in statuses {
        out.add(status);
    }
    out
}

pub fn tail_lines(text: &str, limit: usize) -> String {
    let limit = if limit == 0 { 30 } else { limit };
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let lines: Vec<&str> = trimmed.split('\n').collect();
    let start = lines.len().saturating_sub(limit);
    lines[start..].join("\n")
}

pub fn exit_code(
    summary: &Totals,
    require_all: bool,
    with_app_contract: bool,
) -> i32 {
    let missing_required =
        require_all && (summary.missing > 0 || !with_app_contract);
    if summary.failed > 0
        || summary.timeout > 0
        || summary.static_failure > 0
        || missing_required
    {
        EXIT_ASSERTION
    } else if summary.launch_failure > 0 {
        EXIT_LAUNCH
    } else {
        EXIT_OK
    }
}
