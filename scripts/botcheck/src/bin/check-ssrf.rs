//! SSRF fetch-site gate (issue #2131).
//!
//! Port of scripts/check_ssrf.py. The project's only allowed way to fetch a
//! caller-supplied URL is `botsecurity_core::validation::fetch_user_url`. This
//! gate lists every outbound fetch call under `botserver/` and classifies it
//! as fixed, guarded, allowlisted or a violation.
//!
//! Usage:
//!     check-ssrf --check
//!     check-ssrf --list
//!     check-ssrf --self-test
//!     check-ssrf --root <repo>
//!
//! Exit codes: 0 clean, 1 violations found.

use regex::Regex;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const SCAN_ROOT: &str = "botserver";
const ALLOWLIST: &str = "scripts/ssrf_allowlist.txt";

const GUARD_MARKERS: [&str; 4] = [
    "fetch_user_url",
    "fetch_internal_service_url",
    "validate_url_ssrf_strict",
    "validate_url_ssrf",
];

const GUARD_IMPL: [&str; 2] = [
    "botserver/crates/botsecurity-core/src/validation/ssrf_fetch.rs",
    "botserver/crates/botsecurity-core/src/validation/ssrf_guard.rs",
];

struct Patterns {
    fetch_call: Regex,
    fn_start: Regex,
    literal_url: Regex,
    format_prefix: Regex,
    non_url_literal: Regex,
}

impl Patterns {
    fn new() -> Result<Self, regex::Error> {
        Ok(Self {
            fetch_call: Regex::new(
                r"(?:reqwest::get\s*\(|(?:\bself\.client\b|\bself\.http_client\b|\bclient\b|\bhttp_client\b|\breqwest_client\b)\s*\.\s*get\s*\()",
            )?,
            fn_start: Regex::new(
                r"^(?P<indent>\s*)(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+\w+",
            )?,
            literal_url: Regex::new(r#"^\s*&?\s*(?:b)?"https?://"#)?,
            format_prefix: Regex::new(
                r#"^\s*&?\s*(?:format|concat)!\s*\(\s*(?:b)?"https?://"#,
            )?,
            non_url_literal: Regex::new(r#"^\s*&?\s*"[^"]*"\s*$"#)?,
        })
    }
}

#[derive(Clone)]
struct Site {
    path: String,
    line: usize,
    argument: String,
    status: String,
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

fn is_test_file(relative: &Path) -> bool {
    let name = match relative.file_name().and_then(|part| part.to_str()) {
        Some(name) => name,
        None => "",
    };
    name == "tests.rs"
        || name.ends_with("_tests.rs")
        || relative
            .components()
            .any(|component| component.as_os_str().to_str() == Some("tests"))
        || name == "test.rs"
}

fn collect_rust_files(dir: &Path, files: &mut Vec<PathBuf>) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => continue,
        };
        let path = entry.path();
        let file_type = match entry.file_type() {
            Ok(file_type) => file_type,
            Err(_) => continue,
        };
        if file_type.is_dir() {
            if path.file_name().and_then(|name| name.to_str()) == Some("target") {
                continue;
            }
            collect_rust_files(&path, files);
        } else if file_type.is_file() && path.extension().and_then(|ext| ext.to_str()) == Some("rs")
        {
            files.push(path);
        }
    }
}

fn rust_files(root: &Path) -> Vec<PathBuf> {
    let scan = root.join(SCAN_ROOT);
    if !scan.is_dir() {
        return Vec::new();
    }
    let mut paths = Vec::new();
    collect_rust_files(&scan, &mut paths);
    paths.sort();
    let mut files = Vec::new();
    for path in paths {
        if path
            .components()
            .any(|component| component.as_os_str().to_str() == Some("target"))
        {
            continue;
        }
        let relative = match path.strip_prefix(root) {
            Ok(relative) => relative.to_path_buf(),
            Err(_) => continue,
        };
        if is_test_file(&relative) {
            continue;
        }
        files.push(relative);
    }
    files
}

fn call_argument(chars: &[char], open_paren: usize, limit: usize) -> String {
    let mut depth = 0i32;
    let mut out = String::new();
    let end = chars.len().min(open_paren.saturating_add(limit));
    if open_paren >= chars.len() {
        return out;
    }
    for &ch in &chars[open_paren..end] {
        if ch == '(' {
            depth += 1;
            if depth == 1 {
                continue;
            }
        } else if ch == ')' {
            depth -= 1;
            if depth == 0 {
                break;
            }
        }
        out.push(ch);
    }
    out
}

fn enclosing_function(
    lines: &[&str],
    line_index: usize,
    fn_start: &Regex,
) -> (usize, usize) {
    let mut start: Option<usize> = None;
    let mut indent = "";
    if !lines.is_empty() {
        let last = line_index.min(lines.len() - 1);
        for index in (0..=last).rev() {
            if let Some(captures) = fn_start.captures(lines[index]) {
                start = Some(index);
                indent = captures.name("indent").map(|m| m.as_str()).unwrap_or("");
                break;
            }
        }
    }
    let start = match start {
        Some(index) => index,
        None => return (0, lines.len().saturating_sub(1)),
    };
    let closing = format!("{indent}}}");
    let mut end = lines.len().saturating_sub(1);
    for (index, line) in lines.iter().enumerate().skip(start + 1) {
        if *line == closing || line.trim_end() == closing {
            end = index;
            break;
        }
    }
    (start, end)
}

fn variable_is_fixed(body: &str, argument: &str, patterns: &Patterns) -> bool {
    let name = argument.trim().trim_start_matches('&').trim();
    let mut chars = name.chars();
    let valid_first = match chars.next() {
        Some(ch) => ch.is_ascii_alphabetic() || ch == '_',
        None => false,
    };
    if !valid_first || !chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_') {
        return false;
    }
    let pattern = format!(
        r"let\s+(?:mut\s+)?{}(?:\s*:\s*[^=]+)?\s*=\s*([^;]+);",
        regex::escape(name)
    );
    let re = match Regex::new(&pattern) {
        Ok(re) => re,
        Err(_) => return false,
    };
    for captures in re.captures_iter(body) {
        if captures.get(1).is_some_and(|rhs| {
            let rhs = rhs.as_str();
            patterns.literal_url.is_match(rhs) || patterns.format_prefix.is_match(rhs)
        }) {
            return true;
        }
    }
    false
}

fn classify(argument: &str, body: &str, patterns: &Patterns) -> String {
    if patterns.literal_url.is_match(argument) || patterns.format_prefix.is_match(argument) {
        return "fixed".to_string();
    }
    if patterns.non_url_literal.is_match(argument) {
        return "not-a-fetch".to_string();
    }
    if variable_is_fixed(body, argument, patterns) {
        return "fixed".to_string();
    }
    if GUARD_MARKERS
        .iter()
        .copied()
        .any(|marker| body.contains(marker))
    {
        return "guarded".to_string();
    }
    "violation".to_string()
}

fn scan_text(relative: &str, text: &str, patterns: &Patterns) -> Vec<Site> {
    let mut sites = Vec::new();
    let lines = py_splitlines(text);
    let chars: Vec<char> = text.chars().collect();
    for matched in patterns.fetch_call.find_iter(text) {
        let match_start = matched.start();
        let line_no = text
            .get(..match_start)
            .map(|prefix| prefix.bytes().filter(|&byte| byte == b'\n').count())
            .unwrap_or(0)
            + 1;
        let line_start = text
            .get(..match_start)
            .and_then(|prefix| prefix.rfind('\n'))
            .map(|index| index + 1)
            .unwrap_or(0);
        let line_prefix = text
            .get(line_start..match_start)
            .unwrap_or("")
            .trim_start();
        if line_prefix.starts_with("//") || line_prefix.starts_with("*") {
            continue;
        }
        let byte_open = text
            .get(match_start..)
            .and_then(|tail| tail.find('('))
            .map(|offset| match_start + offset)
            .unwrap_or(match_start);
        let char_open = text
            .get(..byte_open)
            .map(|prefix| prefix.chars().count())
            .unwrap_or(0);
        let argument = call_argument(&chars, char_open, 600);
        let (start, end) =
            enclosing_function(&lines, line_no.saturating_sub(1), &patterns.fn_start);
        let body = lines
            .get(start..=end)
            .map(|slice| slice.join("\n"))
            .unwrap_or_default();
        let argument_summary: String = argument
            .trim()
            .replace('\n', " ")
            .chars()
            .take(120)
            .collect();
        let status = classify(&argument, &body, patterns);
        sites.push(Site {
            path: relative.to_string(),
            line: line_no,
            argument: argument_summary,
            status,
        });
    }
    sites
}

fn read_allowlist(root: &Path) -> Result<Vec<(String, String)>, String> {
    let path = root.join(ALLOWLIST);
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(&path).map_err(|error| format!("cannot read {ALLOWLIST}: {error}"))?;
    let mut entries = Vec::new();
    for raw in py_splitlines(&text) {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (target, reason) = match line.split_once('#') {
            Some((target, reason)) => (target, reason),
            None => (line, ""),
        };
        entries.push((target.trim().to_string(), reason.trim().to_string()));
    }
    Ok(entries)
}

fn collect(root: &Path, patterns: &Patterns) -> Result<Vec<Site>, String> {
    let mut sites = Vec::new();
    for relative in rust_files(root) {
        let posix = relative.to_string_lossy().replace('\\', "/");
        if GUARD_IMPL.contains(&posix.as_str()) {
            continue;
        }
        let bytes = fs::read(root.join(&relative))
            .map_err(|error| format!("cannot read {posix}: {error}"))?;
        let text = String::from_utf8_lossy(&bytes).into_owned();
        for site in scan_text(&posix, &text, patterns) {
            if site.status != "not-a-fetch" {
                sites.push(site);
            }
        }
    }
    Ok(sites)
}

fn run_check(root: &Path, list_only: bool, patterns: &Patterns) -> Result<i32, String> {
    let allowlist = read_allowlist(root)?;
    let allowed: Vec<&str> = allowlist.iter().map(|(path, _)| path.as_str()).collect();
    let mut used: Vec<String> = Vec::new();
    let mut failures = 0usize;

    let mut sites = collect(root, patterns)?;
    for site in &mut sites {
        if site.status == "violation" && allowed.contains(&site.path.as_str()) {
            if !used.contains(&site.path) {
                used.push(site.path.clone());
            }
            site.status = "allowlist".to_string();
        }
    }

    if list_only {
        for site in &sites {
            println!(
                "{:<10} {}:{}  {}",
                site.status, site.path, site.line, site.argument
            );
        }
        println!("\n{} fetch site(s)", sites.len());
    }

    for site in &sites {
        if site.status == "violation" {
            eprintln!(
                "{}:{}: unguarded fetch of a variable URL ({}) — call fetch_user_url() or justify it in {}",
                site.path, site.line, site.argument, ALLOWLIST
            );
            failures += 1;
        }
    }

    for (path, reason) in &allowlist {
        if reason.is_empty() {
            eprintln!("{ALLOWLIST}: entry without a reason: {path}");
            failures += 1;
        }
        if !used.contains(path) {
            eprintln!(
                "{ALLOWLIST}: stale entry (no unguarded fetch anymore): {path}"
            );
            failures += 1;
        }
    }

    if failures > 0 {
        eprintln!(
            "\n{failures} SSRF fetch-site violation(s). Route the call through botsecurity_core::validation::fetch_user_url (public targets) or fetch_internal_service_url (allowlisted internal services)."
        );
        return Ok(1);
    }
    println!("ssrf: clean ({} fetch site(s))", sites.len());
    Ok(0)
}

fn self_test(patterns: &Patterns) -> i32 {
    let mut failures = 0usize;

    let unguarded = scan_text(
        "botserver/src/x.rs",
        "async fn fetch(url: &str) {\n    let r = client.get(url).send().await;\n}\n",
        patterns,
    );
    if !unguarded.iter().any(|site| site.status == "violation") {
        eprintln!("self-test: unguarded variable fetch not flagged");
        failures += 1;
    }

    let guarded = scan_text(
        "botserver/src/y.rs",
        "async fn fetch(url: &str) {\n    let r = fetch_user_url(url, &policy).await?;\n    let s = client.get(url).send().await;\n}\n",
        patterns,
    );
    if guarded.iter().any(|site| site.status == "violation") {
        eprintln!("self-test: guarded fetch flagged");
        failures += 1;
    }

    let literal = scan_text(
        "botserver/src/z.rs",
        "async fn probe() {\n    let r = reqwest::get(\"https://example.com/health\").await;\n}\n",
        patterns,
    );
    if literal.iter().any(|site| site.status == "violation") {
        eprintln!("self-test: literal URL flagged");
        failures += 1;
    }

    let format_prefix = scan_text(
        "botserver/src/w.rs",
        "async fn probe(id: &str) {\n    let r = client.get(&format!(\"https://api.example.com/{}\", id)).send().await;\n}\n",
        patterns,
    );
    if format_prefix.iter().any(|site| site.status == "violation") {
        eprintln!("self-test: fixed-host format! flagged");
        failures += 1;
    }

    let not_a_fetch = scan_text(
        "botserver/src/v.rs",
        "fn read(config: &serde_json::Value) {\n    let id = config.get(\"client_id\");\n}\n",
        patterns,
    );
    if not_a_fetch.iter().any(|site| site.status != "not-a-fetch") {
        eprintln!("self-test: JSON map .get() flagged as a fetch");
        failures += 1;
    }

    if failures > 0 {
        return 1;
    }
    println!("ssrf self-test: ok");
    0
}

const USAGE: &str = "usage: check-ssrf [--check] [--list] [--self-test] [--root ROOT]";

fn repo_root() -> PathBuf {
    let joined = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    match fs::canonicalize(&joined) {
        Ok(path) => path,
        Err(_) => joined,
    }
}

fn run() -> Result<ExitCode, String> {
    let patterns = Patterns::new().map_err(|error| format!("invalid regex: {error}"))?;
    let mut list_only = false;
    let mut self_test_flag = false;
    let mut root = repo_root();
    let args: Vec<String> = env::args().skip(1).collect();
    let mut index = 0usize;
    while index < args.len() {
        let argument = &args[index];
        match argument.as_str() {
            "--check" => {}
            "--list" => list_only = true,
            "--self-test" => self_test_flag = true,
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

    if self_test_flag {
        return Ok(if self_test(&patterns) == 0 {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        });
    }
    match run_check(&root, list_only, &patterns) {
        Ok(0) => Ok(ExitCode::SUCCESS),
        Ok(_) => Ok(ExitCode::FAILURE),
        Err(error) => {
            eprintln!("check-ssrf: {error}");
            Ok(ExitCode::FAILURE)
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("check-ssrf: {error}");
            ExitCode::FAILURE
        }
    }
}
