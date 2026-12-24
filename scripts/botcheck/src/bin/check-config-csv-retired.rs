//! Fail when `config.csv` becomes a configuration source again (#3240).
//!
//! Four rules keep it retired:
//! 1. READ — tracked Rust files may name `config.csv` in code only in the importer
//!    or for paths on NO_READ.
//! 2. ENTRY POINT — `sync_bot_config`, the live re-reading entry point, stays deleted.
//! 3. DOCS TO TABLE — every key the BotBook advertises has an owner row.
//! 4. TABLE TO DOCS — every owner row is advertised.
use regex::Regex;
use std::collections::HashSet;
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::{SystemTime, UNIX_EPOCH};

const DOC: &str = "Fail when `config.csv` becomes a configuration source again (#3240).

The file is retired (epic #3233): the Drive monitor imports it once per bot and
then ignores it. Four rules keep it retired, and each one fails CI instead of
relying on a reviewer noticing:

1. READ — a tracked Rust file may name `config.csv` in code only inside the
   importer (`botdrive/src/drive_monitor/types/config_import/`) or in a file on
   ``NO_READ`` with the reason it does not read it. A reader that still has to
   go lives in ``PENDING_READERS``; that list may only shrink.
2. ENTRY POINT — `sync_bot_config`, the live re-reading entry point the shim
   replaced, may not come back.
3. DOCS TO TABLE — every key the BotBook advertises has an owner row, so no
   page tells an operator to set a key nothing imports.
4. TABLE TO DOCS — every owner row is advertised, so no setting hides from the
   operator.

Usage, from the repository root::

    check-config-csv-retired
    check-config-csv-retired --self-test

The owner table is the authority; this script reads it as data
(``mapping_rows.rs``) so the check needs no build.";

const TABLE: &str = "botserver/crates/botdrive/src/drive_monitor/types/config_import/mapping_rows.rs";
const IMPORTER_DIR: &str = "botserver/crates/botdrive/src/drive_monitor/types/config_import/";
const DOC_BEGIN: &str = "<!-- config-keys:begin -->";
const DOC_END: &str = "<!-- config-keys:end -->";
const ROW: &str = r#"\b(?:set|cred|conn|file|record|stack)\(\s*"([^"]+)""#;
const DOC_ROW: &str = r"^\|\s*`([^`]+)`\s*\|";
const LITERAL: &str = r#"(?i)"[^"]*config\.csv[^"]*""#;
const READ_HINTS: [&str; 11] = [
    "join(", "PathBuf", "read_to_string", "fs::", ".exists(", "ends_with(",
    "contains(", "eq_ignore_ascii_case(", "put_object", "format!", "open(",
];
const ENTRY_POINT: &str = "sync_bot_config(";
const ENTRY_POINT_EXEMPT: &str = "botserver/crates/botdrive/src/drive_monitor/types/config_import/guard_tests.rs";
const SELF_SOURCE: &str = "scripts/botcheck/src/bin/check-config-csv-retired.rs";

const NO_READ: [(&str, &str); 4] = [
    ("botserver/crates/botdrive/src/drive_monitor/types/classify_file.rs", "classifies the object as `config` so the importer can find it"),
    ("botserver/src/main_module/git_bot_monitor/bot_config.rs", "refuses to commit the file into the bot repository (#3240)"),
    ("botserver/crates/botattendance/src/prompt_tests.rs", "test fixture: a legacy file on disk proves the prompt ignores it"),
    ("botserver/crates/botcompliance/src/code_scanner/tests.rs", "test fixture: a legacy file on disk is scanned for secrets like any other CSV"),
];
const PENDING_READERS: [(&str, &str); 0] = [];
const TABLE_FIXTURE: &str = r#"const fn set(key: &'static str, surface: Surface, note: &'static str) -> KeyMapping {}
pub const KEY_ROWS: [KeyMapping; 2] = [
    set("llm-model", Surface::Model, "the model picker owns it"),
    set("history-limit", Surface::Knowledge, "the knowledge screen owns it"),
];
"#;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn py_splitlines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0usize;
    let mut chars = text.char_indices().peekable();
    while let Some((index, ch)) = chars.next() {
        if !matches!(ch, '\n' | '\r' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}') { continue; }
        lines.push(&text[start..index]);
        start = index + 1;
        if ch == '\r' {
            if let Some(&(next_index, '\n')) = chars.peek() { chars.next(); start = next_index + 1; }
        }
    }
    if start < text.len() { lines.push(&text[start..]); }
    lines
}

fn read(root: &Path, relative: &str) -> Result<String, String> {
    let path = root.join(relative);
    match fs::read(&path) {
        Ok(bytes) => Ok(String::from_utf8_lossy(&bytes).into_owned()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(format!("cannot read {}: {error}", path.display())),
    }
}

fn tracked(pattern: &str) -> Result<Vec<String>, String> {
    let output = Command::new("git")
        .args(["ls-files", pattern])
        .current_dir(repo_root())
        .output()
        .map_err(|error| format!("cannot run git ls-files {pattern}: {error}"))?;
    if !output.status.success() {
        return Err(format!("git ls-files {pattern} failed: {}", String::from_utf8_lossy(&output.stderr).trim()));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    Ok(py_splitlines(&text).into_iter().filter(|line| !line.is_empty()).map(str::to_string).collect())
}

fn table_keys(text: &str) -> Result<Vec<String>, String> {
    let pattern = Regex::new(ROW).map_err(|error| error.to_string())?;
    let mut keys = Vec::new();
    for captures in pattern.captures_iter(text) {
        if let Some(key) = captures.get(1) { keys.push(key.as_str().to_string()); }
    }
    Ok(keys)
}

fn doc_block(text: &str) -> Result<Option<Vec<String>>, String> {
    let Some(begin) = text.find(DOC_BEGIN) else { return Ok(None); };
    let Some(end) = text.find(DOC_END) else { return Ok(None); };
    if end < begin { return Ok(None); }
    let slice = text.get(begin + DOC_BEGIN.len()..end).unwrap_or("");
    let pattern = Regex::new(DOC_ROW).map_err(|error| error.to_string())?;
    let mut keys = Vec::new();
    for line in py_splitlines(slice) {
        if let Some(captures) = pattern.captures(line.trim()) {
            if let Some(key) = captures.get(1) { keys.push(key.as_str().trim().to_string()); }
        }
    }
    Ok(Some(keys))
}

fn read_sites(root: &Path, rust_files: &[String]) -> Result<Vec<(String, usize)>, String> {
    let literal = Regex::new(LITERAL).map_err(|error| error.to_string())?;
    let mut sites = Vec::new();
    for relative in rust_files {
        let text = read(root, relative)?;
        for (index, line) in py_splitlines(&text).into_iter().enumerate() {
            let code = line.split_once("//").map_or(line, |(before, _)| before);
            if !literal.is_match(code) { continue; }
            if READ_HINTS.iter().any(|hint| code.contains(hint)) {
                sites.push((relative.to_string(), index + 1));
            }
        }
    }
    Ok(sites)
}

fn check_reads(root: &Path, rust_files: &[String]) -> Result<(Vec<String>, Vec<String>), String> {
    let mut findings = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for (relative, number) in read_sites(root, rust_files)? {
        if relative.starts_with(IMPORTER_DIR) { continue; }
        let in_no_read = NO_READ.iter().any(|(path, _)| *path == relative.as_str());
        let in_pending = PENDING_READERS.iter().any(|(path, _)| *path == relative.as_str());
        if in_no_read || in_pending { seen.insert(relative); continue; }
        findings.push(format!(
            "{relative}:{number}: reads config.csv — the file is retired, import once in {IMPORTER_DIR} or add the path to NO_READ with the reason it does not read the file (#3240)"
        ));
    }
    let mut stale = Vec::new();
    for (row, _) in NO_READ.iter().chain(PENDING_READERS.iter()) {
        if !seen.contains(*row) { stale.push((*row).to_string()); }
    }
    Ok((findings, stale))
}

fn check_entry_point(root: &Path, rust_files: &[String]) -> Result<Vec<String>, String> {
    let mut findings = Vec::new();
    for relative in rust_files {
        if relative.as_str() == ENTRY_POINT_EXEMPT { continue; }
        let text = read(root, relative)?;
        if !text.contains(ENTRY_POINT) { continue; }
        findings.push(format!(
            "{relative}: defines or calls {} — the one-shot importer replaced it (#3240)",
            ENTRY_POINT.trim_end_matches('(')
        ));
    }
    Ok(findings)
}

fn py_repr_str(value: &str) -> String {
    let mut out = String::from("'");
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"), '\'' => out.push_str("\\'"), '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"), '\t' => out.push_str("\\t"), other => out.push(other),
        }
    }
    out.push('\'');
    out
}
fn py_list_repr(items: &[String]) -> String {
    let rendered: Vec<String> = items.iter().map(|item| py_repr_str(item)).collect();
    format!("[{}]", rendered.join(", "))
}

fn check_ownership(root: &Path, docs: &[String], table_text: Option<&str>) -> Result<Vec<String>, String> {
    let mut findings = Vec::new();
    let table_source = match table_text { Some(text) => text.to_string(), None => read(root, TABLE)? };
    let owners = table_keys(&table_source)?;
    if owners.is_empty() {
        return Ok(vec![format!("{TABLE}: no key rows found; the table moved and this guard can no longer read it")]);
    }
    let mut blocks: Vec<(String, Vec<String>)> = Vec::new();
    for relative in docs {
        if let Some(keys) = doc_block(&read(root, relative)?)? {
            blocks.push((relative.to_string(), keys));
        }
    }
    if blocks.len() != 1 {
        let paths: Vec<String> = blocks.iter().map(|(path, _)| path.to_string()).collect();
        return Ok(vec![format!(
            "exactly one BotBook page must carry the {DOC_BEGIN} table, found {}: {}",
            blocks.len(), py_list_repr(&paths)
        )]);
    }
    let Some((page, advertised)) = blocks.first() else { return Ok(findings); };
    let known: HashSet<String> = owners.iter().cloned().collect();
    for key in &owners {
        if !advertised.contains(key) {
            findings.push(format!("{page}: the owner table has '{key}' but the page never advertises it — an operator cannot find where to set it (#3240)"));
        }
    }
    for key in advertised {
        if !known.contains(key.as_str()) {
            findings.push(format!("{page}: advertises '{key}' with no owner row in {TABLE} — add the owner or delete the key (#3240)"));
        }
    }
    Ok(findings)
}

fn run_repo(root: &Path) -> Result<ExitCode, String> {
    let mut findings = Vec::new();
    // The checker's own self-test fixtures embed synthetic `config.csv` and
    // `sync_bot_config` strings; they are test data, not repository readers.
    let rust_files: Vec<String> = tracked("*.rs")?
        .into_iter()
        .filter(|path| path != SELF_SOURCE)
        .collect();
    let (read_findings, stale) = check_reads(root, &rust_files)?;
    findings.extend(read_findings);
    findings.extend(check_entry_point(root, &rust_files)?);
    findings.extend(check_ownership(root, &tracked("botbook/src/*.md")?, None)?);
    if !findings.is_empty() {
        for finding in &findings { println!("{finding}"); }
        println!("check_config_csv_retired: FAIL — {} violation(s)", findings.len());
        return Ok(ExitCode::FAILURE);
    }
    for row in &stale {
        eprintln!("check_config_csv_retired: note — {row} is listed but no longer names the file; delete the row so the lists keep their meaning");
    }
    let owners = table_keys(&read(root, TABLE)?)?;
    println!(
        "check_config_csv_retired: OK — {} Rust file(s) scanned, {} key(s) owned, {} reader(s) pending",
        rust_files.len(), owners.len(), PENDING_READERS.len()
    );
    Ok(ExitCode::SUCCESS)
}

fn write_fixture(root: &Path, relative: &str, body: &str) -> Result<(), String> {
    let path = root.join(relative);
    if let Some(parent) = path.parent() { fs::create_dir_all(parent).map_err(|error| error.to_string())?; }
    fs::write(&path, body).map_err(|error| error.to_string())
}

struct TempDir { path: PathBuf }
impl TempDir {
    fn new(prefix: &str) -> Result<Self, String> {
        let base = env::temp_dir();
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        for attempt in 0..100u32 {
            let path = base.join(format!("{prefix}{}-{nanos}-{attempt}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path }),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(format!("cannot create temp dir: {e}")),
            }
        }
        Err("cannot create unique temp dir".to_string())
    }
}
impl Drop for TempDir {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.path); }
}

fn expect_finding(failures: &mut Vec<String>, label: &str, findings: &[String], needle: &str) {
    if !findings.iter().any(|finding| finding.contains(needle)) {
        failures.push(format!(
            "{label}: expected a finding mentioning {}, got {}",
            py_repr_str(needle), py_list_repr(findings)
        ));
    }
}

fn self_test() -> Result<ExitCode, String> {
    let mut failures = Vec::new();
    let dir = TempDir::new("config-csv-retired-")?;
    let root = &dir.path;
    write_fixture(root, "crates/foo/src/reader.rs", "p.join(\"config.csv\");\n")?;
    write_fixture(root, "botserver/crates/botdrive/src/drive_monitor/types/classify_file.rs", "lower.ends_with(\"config.csv\");\n")?;
    write_fixture(root, "crates/foo/src/prose.rs", "let note = \"config.csv is retired\";\n")?;
    let (read_findings, _) = check_reads(root, &[
        "crates/foo/src/reader.rs".to_string(),
        "botserver/crates/botdrive/src/drive_monitor/types/classify_file.rs".to_string(),
        "crates/foo/src/prose.rs".to_string(),
    ])?;
    expect_finding(&mut failures, "rule 1 (new reader)", &read_findings, "crates/foo/src/reader.rs:1");
    write_fixture(root, "crates/foo/src/sync.rs", "pub fn sync_bot_config() {}\n")?;
    let sync_findings = check_entry_point(root, &["crates/foo/src/sync.rs".to_string()])?;
    expect_finding(&mut failures, "rule 2 (entry point)", &sync_findings, "sync_bot_config");
    let page = "botbook/src/10-configuration-deployment/config-csv.md";
    write_fixture(root, page, &format!("{DOC_BEGIN}\n| `llm-model` | Settings > Model | yes | x |\n{DOC_END}\n"))?;
    let hidden_findings = check_ownership(root, &[page.to_string()], Some(TABLE_FIXTURE))?;
    expect_finding(&mut failures, "rule 4 (hidden owner)", &hidden_findings, "history-limit");
    write_fixture(root, page, &format!("{DOC_BEGIN}\n| `llm-model` | Settings > Model | yes | x |\n| `history-limit` | Settings > Knowledge | yes | x |\n| `gone-key` | Settings > Model | yes | x |\n{DOC_END}\n"))?;
    let unowned_findings = check_ownership(root, &[page.to_string()], Some(TABLE_FIXTURE))?;
    expect_finding(&mut failures, "rule 3 (unowned key)", &unowned_findings, "gone-key");
    write_fixture(root, page, &format!("{DOC_BEGIN}\n| `llm-model` | Settings > Model | yes | x |\n| `history-limit` | Settings > Knowledge | yes | x |\n{DOC_END}\n"))?;
    if !check_ownership(root, &[page.to_string()], Some(TABLE_FIXTURE))?.is_empty() {
        failures.push("a consistent table and page must pass".to_string());
    }
    if failures.is_empty() {
        println!("check_config_csv_retired --self-test: OK — new reader, entry point, hidden owner and unowned key each reported");
        Ok(ExitCode::SUCCESS)
    } else {
        for failure in &failures { eprintln!("check_config_csv_retired --self-test: FAIL — {failure}"); }
        Ok(ExitCode::FAILURE)
    }
}

fn run() -> Result<ExitCode, String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.len() == 1 && args.first().is_some_and(|argument| argument == "--self-test") {
        return self_test();
    }
    if args.iter().any(|argument| argument.starts_with("--")) {
        eprintln!("{DOC}");
        return Ok(ExitCode::from(2));
    }
    run_repo(&repo_root())
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => { eprintln!("check-config-csv-retired: {error}"); ExitCode::FAILURE }
    }
}
