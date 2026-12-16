//! Upload-validation gate (#2132): upload handlers must call validate_upload.

use regex::Regex;
use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::SystemTime;

const SCAN_ROOTS: [&str; 2] = ["botserver/src", "botserver/crates"];
const SKIP_PARTS: [&str; 3] = ["/target/", "/tests/", "/test/"];
const VALIDATOR: &str = "validate_upload(";
const SIZE_CHECK: &str = "check_declared_length(";
const USAGE: &str = "usage: check-upload-validation [-h] [--check] [--json] [--self-test]";

const UNVALIDATED: &str = "pub async fn upload(\n    State(state): State<Arc<AppState>>,\n    mut multipart: axum::extract::Multipart,\n) -> impl IntoResponse { persist(); }\n";

struct Patterns {
    fn_start: Regex,
    body_extractor: Regex,
}

impl Patterns {
    fn new() -> Result<Self, regex::Error> {
        Ok(Self {
            fn_start: Regex::new(r"^\s*pub async fn\s+([a-z0-9_]+)\s*(?:<[^>]*>)?\s*\(")?,
            body_extractor: Regex::new(r"body:\s*(?:axum::body::)?(Bytes|String|Body)\b")?,
        })
    }
}

struct Config {
    root: PathBuf,
    allowlist: PathBuf,
}

struct Handler {
    path: String,
    function: String,
    kind: String,
    validator: bool,
    size_check: bool,
}

impl Handler {
    fn key(&self) -> String {
        format!("{}::{}", self.path, self.function)
    }
}

struct Report {
    handlers: Vec<Handler>,
    allowlisted: BTreeSet<String>,
    violations: Vec<String>,
    stale_allowlist: Vec<String>,
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn env_path(name: &str) -> Option<PathBuf> {
    env::var(name)
        .ok()
        .and_then(|value| if value.is_empty() { None } else { Some(PathBuf::from(value)) })
}

fn config() -> Config {
    let root = env_path("GB_UPLOAD_VALIDATION_ROOT").unwrap_or_else(repo_root);
    let allowlist = env_path("GB_UPLOAD_VALIDATION_ALLOWLIST")
        .unwrap_or_else(|| repo_root().join("scripts").join("upload_validation_allowlist.txt"));
    Config { root, allowlist }
}

fn collect_rs(dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rs(&path, files);
        } else if path.is_file() && path.extension().and_then(|v| v.to_str()) == Some("rs") {
            files.push(path);
        }
    }
}

fn iter_sources(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for scan_root in SCAN_ROOTS {
        let base = root.join(scan_root);
        if !base.exists() { continue; }
        let mut found = Vec::new();
        collect_rs(&base, &mut found);
        for path in found {
            let posix = format!("/{}/", path.to_string_lossy().replace('\\', "/"));
            if SKIP_PARTS.iter().any(|part| posix.contains(part)) { continue; }
            files.push(path);
        }
    }
    files.sort_by(|a, b| a.to_string_lossy().cmp(&b.to_string_lossy()));
    files
}

fn signature(text: &str, start: usize) -> String {
    let mut depth = 0i32;
    for (index, ch) in text.char_indices().skip_while(|&(index, _)| index < start) {
        if ch == '(' {
            depth += 1;
        } else if ch == ')' {
            depth -= 1;
            if depth == 0 {
                return text.get(start..index + ch.len_utf8()).unwrap_or("").to_string();
            }
        }
    }
    let mut end = start.saturating_add(400).min(text.len());
    while end > start && !text.is_char_boundary(end) {
        end -= 1;
    }
    text.get(start..end).unwrap_or("").to_string()
}

fn handler_chunks(text: &str, patterns: &Patterns) -> Vec<(String, String, String)> {
    let matches: Vec<(usize, String)> = patterns
        .fn_start
        .captures_iter(text)
        .filter_map(|caps| {
            let whole = caps.get(0)?;
            let name = caps.get(1)?.as_str().to_string();
            Some((whole.start(), name))
        })
        .collect();
    let mut chunks = Vec::new();
    for (index, (start, function)) in matches.iter().enumerate() {
        let Some(offset) = text.get(*start..).and_then(|tail| tail.find('(')) else { continue };
        let open_paren = start.saturating_add(offset);
        let sig = signature(text, open_paren);
        let end = matches.get(index + 1).map(|(next_start, _)| *next_start).unwrap_or(text.len());
        let body = text.get(*start..end).unwrap_or("").to_string();
        chunks.push((function.clone(), sig, body));
    }
    chunks
}

fn classify(sig: &str, patterns: &Patterns) -> Option<String> {
    if sig.contains("&self") || sig.contains("&mut self") { return None; }
    if sig.contains("Multipart") { return Some("multipart".to_string()); }
    patterns.body_extractor.captures(sig).and_then(|caps| caps.get(1))
        .map(|matched| format!("body:{}", matched.as_str()))
}

fn load_allowlist(path: &Path) -> Result<Vec<String>, std::io::Error> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let bytes = fs::read(path)?;
    let text = String::from_utf8_lossy(&bytes);
    let mut keys: Vec<String> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let key = match line.split_once('|') {
            Some((head, _)) => head.trim(),
            None => line,
        };
        if !keys.iter().any(|existing| existing == key) { keys.push(key.to_string()); }
    }
    Ok(keys)
}

fn scan(config: &Config, patterns: &Patterns) -> Result<Report, Box<dyn std::error::Error>> {
    let allow = load_allowlist(&config.allowlist)?;
    let mut report = Report {
        handlers: Vec::new(), allowlisted: BTreeSet::new(),
        violations: Vec::new(), stale_allowlist: Vec::new(),
    };
    let mut matched_allow: BTreeSet<String> = BTreeSet::new();
    for path in iter_sources(&config.root) {
        let rel = path.strip_prefix(&config.root).unwrap_or(path.as_path())
            .to_string_lossy().replace('\\', "/");
        let bytes = fs::read(&path)?;
        let text = String::from_utf8_lossy(&bytes);
        for (function, sig, body) in handler_chunks(&text, patterns) {
            let Some(kind) = classify(&sig, patterns) else { continue };
            let handler = Handler {
                path: rel.clone(), function: function.clone(), kind: kind.clone(),
                validator: body.contains(VALIDATOR), size_check: body.contains(SIZE_CHECK),
            };
            let key = handler.key();
            let validator = handler.validator;
            report.handlers.push(handler);
            if validator { continue; }
            if allow.iter().any(|entry| entry == &key) {
                matched_allow.insert(key.clone());
                report.allowlisted.insert(key.clone());
                continue;
            }
            report.violations.push(format!(
                "{rel}:{function}: {kind} handler does not call botsecurity_core::upload_policy::validate_upload"
            ));
        }
    }
    report.stale_allowlist = allow.into_iter()
        .filter(|key| !matched_allow.contains(key)).collect();
    Ok(report)
}

fn render(report: &Report) -> String {
    let mut lines = vec!["Upload surfaces (#2132):".to_string(), String::new()];
    let width = report.handlers.iter().map(|handler| handler.path.chars().count()).max().unwrap_or(10);
    for handler in &report.handlers {
        let state = if handler.validator { "validated" }
            else if report.allowlisted.contains(&handler.key()) { "allowlisted" }
            else { "NOT VALIDATED" };
        let size = if handler.size_check { "size-precheck" } else { "-" };
        lines.push(format!(
            "  {:<width$}  {:<40} {:<12} {:<14} {}",
            handler.path, handler.function, handler.kind, state, size, width = width
        ));
    }
    lines.push(String::new());
    let validated = report.handlers.iter().filter(|h| h.validator).count();
    lines.push(format!(
        "handlers: {}  validated: {validated}  allowlisted: {}",
        report.handlers.len(), report.allowlisted.len()
    ));
    if !report.violations.is_empty() {
        lines.push(String::new());
        lines.push("VIOLATIONS:".to_string());
        lines.extend(report.violations.iter().map(|v| format!("  {v}")));
    }
    if !report.stale_allowlist.is_empty() {
        lines.push(String::new());
        lines.push("STALE ALLOWLIST ENTRIES (remove them):".to_string());
        lines.extend(report.stale_allowlist.iter().map(|key| format!("  {key}")));
    }
    lines.join("\n")
}

fn json_string(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_string())
}

fn append_string_array(out: &mut String, items: &[String]) {
    if items.is_empty() {
        out.push_str("[]");
        return;
    }
    out.push_str("[\n");
    for (index, item) in items.iter().enumerate() {
        out.push_str("    ");
        out.push_str(&json_string(item));
        if index + 1 < items.len() {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("  ]");
}

fn render_json(report: &Report) -> String {
    let mut out = String::from("{\n  \"handlers\": ");
    if report.handlers.is_empty() {
        out.push_str("[]");
    } else {
        out.push_str("[\n");
        for (index, handler) in report.handlers.iter().enumerate() {
            out.push_str("    {\n");
            out.push_str(&format!("      \"path\": {},\n", json_string(&handler.path)));
            out.push_str(&format!("      \"function\": {},\n", json_string(&handler.function)));
            out.push_str(&format!("      \"kind\": {},\n", json_string(&handler.kind)));
            let validator = if handler.validator { "true" } else { "false" };
            let size_check = if handler.size_check { "true" } else { "false" };
            out.push_str(&format!("      \"validator\": {validator},\n"));
            out.push_str(&format!("      \"size_check\": {size_check}\n"));
            out.push_str("    }");
            if index + 1 < report.handlers.len() {
                out.push(',');
            }
            out.push('\n');
        }
        out.push_str("  ]");
    }
    out.push_str(",\n  \"violations\": ");
    append_string_array(&mut out, &report.violations);
    out.push_str(",\n  \"stale_allowlist\": ");
    append_string_array(&mut out, &report.stale_allowlist);
    out.push_str("\n}");
    out
}

fn validated_source() -> String {
    UNVALIDATED.replace("persist();", "let _ = validate_upload(1, 2, 3, 4); persist();")
}

fn run_gate(root: &Path, allowlist: &Path) -> i32 {
    let exe = match env::current_exe() {
        Ok(exe) => exe,
        Err(error) => {
            eprintln!("self-test: cannot resolve current executable: {error}");
            return -1;
        }
    };
    let mut command = Command::new(exe);
    command.arg("--check");
    command.env("GB_UPLOAD_VALIDATION_ROOT", root);
    command.env("GB_UPLOAD_VALIDATION_ALLOWLIST", allowlist);
    match command.output() {
        Ok(output) => output.status.code().unwrap_or(-1),
        Err(error) => {
            eprintln!("self-test: cannot run gate: {error}");
            -1
        }
    }
}

fn fixture_test(root: &Path) -> Result<bool, Box<dyn std::error::Error>> {
    let source = root.join("botserver").join("src").join("fake").join("upload.rs");
    if let Some(parent) = source.parent() {
        fs::create_dir_all(parent)?;
    }
    let allowlist = root.join("allowlist.txt");
    fs::write(&allowlist, "")?;

    fs::write(&source, UNVALIDATED)?;
    if run_gate(root, &allowlist) != 1 {
        println!("self-test FAILED: an unvalidated upload handler passed");
        return Ok(false);
    }
    fs::write(&source, validated_source())?;
    if run_gate(root, &allowlist) != 0 {
        println!("self-test FAILED: a validated upload handler was refused");
        return Ok(false);
    }
    fs::write(
        &allowlist,
        "botserver/src/fake/upload.rs::gone | stale entry\n",
    )?;
    if run_gate(root, &allowlist) != 1 {
        println!("self-test FAILED: a stale allowlist entry passed");
        return Ok(false);
    }
    Ok(true)
}

fn self_test(patterns: &Patterns) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let Some(chunk) = handler_chunks(UNVALIDATED, patterns).into_iter().next() else {
        println!("self-test FAILED: classifier fixture did not produce a handler chunk");
        return Ok(ExitCode::FAILURE);
    };
    if classify(&chunk.1, patterns).as_deref() != Some("multipart") {
        println!("self-test FAILED: classifier did not recognize Multipart");
        return Ok(ExitCode::FAILURE);
    }
    let raw = "pub async fn put(body: axum::body::Body) -> Response {}\n";
    let raw_ok = handler_chunks(raw, patterns).first()
        .and_then(|chunk| classify(&chunk.1, patterns)).as_deref() == Some("body:Body");
    if !raw_ok {
        println!("self-test FAILED: classifier did not recognize body:Body");
        return Ok(ExitCode::FAILURE);
    }
    let json = "pub async fn create(Json(body): Json<Payload>) -> Response {}\n";
    let json_ok = handler_chunks(json, patterns).first()
        .and_then(|chunk| classify(&chunk.1, patterns)).is_none();
    if !json_ok {
        println!("self-test FAILED: classifier treated Json as an upload surface");
        return Ok(ExitCode::FAILURE);
    }
    let stamp = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH)
        .map(|duration| duration.as_nanos()).unwrap_or(0);
    let root = env::temp_dir().join(format!(
        "gb-upload-validation-selftest-{}-{stamp}", std::process::id()
    ));
    fs::create_dir_all(&root)?;
    let outcome = fixture_test(&root);
    let _ = fs::remove_dir_all(&root);
    if !outcome? {
        return Ok(ExitCode::FAILURE);
    }
    println!("check_upload_validation self-test: OK");
    Ok(ExitCode::SUCCESS)
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let patterns = Patterns::new()?;
    let mut check_flag = false;
    let mut json_flag = false;
    let mut selftest = false;
    let args: Vec<String> = env::args().skip(1).collect();
    for arg in &args {
        match arg.as_str() {
            "--check" => check_flag = true,
            "--json" => json_flag = true,
            "--self-test" => selftest = true,
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(ExitCode::SUCCESS);
            }
            other => {
                eprintln!("error: unrecognized argument: {other}");
                eprintln!("{USAGE}");
                return Ok(ExitCode::from(2));
            }
        }
    }
    if selftest {
        return self_test(&patterns);
    }
    let config = config();
    let report = scan(&config, &patterns)?;
    if json_flag {
        println!("{}", render_json(&report));
    } else {
        println!("{}", render(&report));
    }
    if check_flag && (!report.violations.is_empty() || !report.stale_allowlist.is_empty()) {
        return Ok(ExitCode::FAILURE);
    }
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("check-upload-validation: {error}");
            ExitCode::FAILURE
        }
    }
}
