//! Prove the supply-chain audits run on BOTH CI hosts (#2744).
//!
//! Port of scripts/check_supply_chain_gates.py. Parses the GitHub and Forgejo
//! security manifests and asserts every blocking audit job is reachable off
//! github.com, only the SARIF uploads are GitHub-gated, parity holds across
//! both manifests, and neither references repository secrets.
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{self, ExitCode};
use std::time::{SystemTime, UNIX_EPOCH};
const AUDIT_JOBS: [&str; 6] = ["supply-chain", "osv", "secrets", "python", "sbom", "workflow-lint"];
const PARITY_MARKERS: [(&str, &str); 15] = [
    ("cargo-deny --all-features check advisories bans licenses sources", "cargo-deny advisories/bans/licenses/sources"),
    ("python3 scripts/audit-report.py", "RustSec advisory DB record"),
    ("python3 scripts/check_osv_allowlist.py", "OSV dated allowlist gate"),
    ("scripts/osv_allowlist_npm.txt", "npm lockfile advisory baseline"),
    ("gitleaks git", "full-history secret scan"),
    ("pip-audit", "Python dependency audit"),
    ("syft dir:.", "SPDX SBOM generation"),
    ("actionlint", "workflow syntax lint"),
    ("python3 scripts/check_pip_audit_coverage.py", "pip-audit coverage"),
    ("python3 scripts/check_workflow_pinning.py", "uses: SHA pinning"),
    ("python3 scripts/check_component_checksums.py", "component checksum pins"),
    ("--js-manifest botui/ui/suite/js/vendor/vendored-js.toml", "vendored JS hash pins"),
    ("python3 scripts/check_third_party_licenses.py", "third-party license entries"),
    ("python3 scripts/check_workflow_downloads.py", "download checksum verification"),
    ("python3 scripts/check_supply_chain_gates.py", "this parity gate"),
];
const SERVER_URL: &str = "github.server_url";
const GITHUB_ONLY: &str = "github.server_url == 'https://github.com'";
const SARIF_ACTION: &str = "github/codeql-action/upload-sarif";
const USAGE: &str = "usage: check-supply-chain-gates [-h] [--github GITHUB] [--forgejo FORGEJO] [--self-test]";
enum Scalar { Str(String), Other(String) }
impl Scalar {
    fn as_str(&self) -> Option<&str> {
        match self { Scalar::Str(value) => Some(value), Scalar::Other(_) => None }
    }
    fn display(&self) -> &str {
        match self { Scalar::Str(value) | Scalar::Other(value) => value }
    }
}
#[derive(Default)]
struct Step { if_expr: Option<String>, name: Option<String>, uses: Option<String> }
#[derive(Default)]
struct Job { if_expr: Option<String>, steps: Vec<Step> }
struct ContentLine<'a> { indent: usize, text: &'a str }
fn strip_comment(value: &str) -> &str {
    let mut prev_whitespace = true;
    for (index, ch) in value.char_indices() {
        if ch == '#' && prev_whitespace { return value[..index].trim_end(); }
        prev_whitespace = ch.is_whitespace();
    }
    value.trim_end()
}
fn parse_quoted(body: &str, single: bool) -> String {
    let mut out = String::new();
    let mut chars = body.chars().peekable();
    while let Some(ch) = chars.next() {
        if single {
            if ch == '\'' {
                if chars.peek() == Some(&'\'') { chars.next(); out.push('\''); continue; }
                break;
            }
        } else if ch == '"' {
            break;
        } else if ch == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'), Some('t') => out.push('\t'),
                Some('r') => out.push('\r'), Some('"') => out.push('"'),
                Some('\\') => out.push('\\'), Some(other) => out.push(other), None => {}
            }
            continue;
        }
        out.push(ch);
    }
    out
}
fn parse_scalar(raw: &str) -> Scalar {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return Scalar::Other("None".to_string());
    }
    if let Some(body) = trimmed.strip_prefix('\'') { return Scalar::Str(parse_quoted(body, true)); }
    if let Some(body) = trimmed.strip_prefix('"') { return Scalar::Str(parse_quoted(body, false)); }
    let plain = strip_comment(trimmed);
    if plain.is_empty() { return Scalar::Other("None".to_string()); }
    match plain {
        "null" | "Null" | "NULL" | "~" => return Scalar::Other("None".to_string()),
        "true" | "True" | "TRUE" => return Scalar::Other("True".to_string()),
        "false" | "False" | "FALSE" => return Scalar::Other("False".to_string()),
        _ => {}
    }
    if plain.parse::<i64>().is_ok() || plain.parse::<f64>().is_ok() {
        return Scalar::Other(plain.to_string());
    }
    if plain == "|" || plain == ">" || plain.starts_with("|-") || plain.starts_with(">-") {
        return Scalar::Str(String::new());
    }
    Scalar::Str(plain.to_string())
}
fn parse_key_value(text: &str) -> Option<(String, &str)> {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (index, ch) in text.char_indices() {
        if let Some(active) = quote {
            if active == '"' {
                if escaped { escaped = false; }
                else if ch == '\\' { escaped = true; }
                else if ch == '"' { quote = None; }
            } else if ch == '\'' { quote = None; }
            continue;
        }
        if ch == '\'' || ch == '"' { quote = Some(ch); continue; }
        if ch == ':' {
            let after = &text[index + 1..];
            if after.is_empty() || after.chars().next().map_or(false, |c| c.is_whitespace()) {
                let key = parse_scalar(text[..index].trim()).display().to_string();
                return Some((key, after.trim()));
            }
        }
    }
    None
}
fn content_lines(text: &str) -> Result<Vec<ContentLine<'_>>, String> {
    let mut lines = Vec::new();
    for raw in text.split('\n') {
        let raw = raw.trim_end_matches('\r');
        let mut indent = 0usize;
        let mut rest = raw;
        loop {
            if let Some(stripped) = rest.strip_prefix(' ') { indent += 1; rest = stripped; }
            else if rest.starts_with('\t') {
                return Err("found a tab character where an indentation space is expected".to_string());
            } else { break; }
        }
        let trimmed = rest.trim_end();
        if trimmed.is_empty() || trimmed.starts_with('#') { continue; }
        if indent == 0 && (trimmed == "---" || trimmed == "..." || trimmed.starts_with('%')) { continue; }
        lines.push(ContentLine { indent, text: trimmed });
    }
    Ok(lines)
}
fn apply_step_field(step: &mut Step, key: &str, raw: &str) {
    let scalar = parse_scalar(raw);
    match key {
        "if" => step.if_expr = scalar.as_str().map(str::to_string),
        "name" => step.name = Some(scalar.display().to_string()),
        "uses" => step.uses = Some(scalar.display().to_string()),
        _ => {}
    }
}
fn is_dash_line(text: &str) -> bool {
    match text.strip_prefix('-') {
        Some(rest) => rest.is_empty() || rest.starts_with(' ') || rest.starts_with('\t'),
        None => false,
    }
}
fn parse_steps(region: &[ContentLine<'_>]) -> Vec<Step> {
    let mut steps = Vec::new();
    let item_indent = match region.iter().find(|line| is_dash_line(line.text)) {
        Some(line) => line.indent,
        None => return steps,
    };
    let mut current: Option<Step> = None;
    let mut field_indent: Option<usize> = None;
    for line in region {
        if line.indent == item_indent && is_dash_line(line.text) {
            if let Some(step) = current.take() { steps.push(step); }
            let mut step = Step::default();
            let after = line.text.strip_prefix('-').unwrap_or("");
            let spaces = after.len() - after.trim_start_matches(' ').len();
            let rest = after.trim_start_matches(' ');
            if !rest.is_empty() && !rest.starts_with('#') {
                field_indent = Some(item_indent + 1 + spaces);
                if let Some((key, raw)) = parse_key_value(rest) { apply_step_field(&mut step, &key, raw); }
            } else { field_indent = None; }
            current = Some(step);
        } else if line.indent > item_indent {
            if let Some(step) = current.as_mut() {
                let direct = match field_indent {
                    Some(value) => value,
                    None => { field_indent = Some(line.indent); line.indent }
                };
                if line.indent == direct {
                    if let Some((key, raw)) = parse_key_value(line.text) { apply_step_field(step, &key, raw); }
                }
            }
        }
    }
    if let Some(step) = current.take() { steps.push(step); }
    steps
}
fn parse_job(body: &[ContentLine<'_>]) -> Job {
    let mut job = Job::default();
    if body.is_empty() { return job; }
    let key_indent = body[0].indent;
    let mut index = 0usize;
    while index < body.len() {
        let line = &body[index];
        if line.indent == key_indent {
            if let Some((key, value_raw)) = parse_key_value(line.text) {
                if key == "if" {
                    job.if_expr = parse_scalar(value_raw).as_str().map(str::to_string);
                } else if key == "steps" {
                    let value = strip_comment(value_raw).trim();
                    let mut end = index + 1;
                    while end < body.len() && body[end].indent > key_indent { end += 1; }
                    job.steps = if value.is_empty() { parse_steps(&body[index + 1..end]) } else { Vec::new() };
                    index = end;
                    continue;
                }
            }
        }
        index += 1;
    }
    job
}
fn parse_jobs(text: &str) -> Result<BTreeMap<String, Job>, String> {
    let lines = content_lines(text)?;
    let mut jobs_index: Option<usize> = None;
    for (index, line) in lines.iter().enumerate() {
        if line.indent != 0 { continue; }
        let Some((key, value_raw)) = parse_key_value(line.text) else { continue; };
        if key != "jobs" { continue; }
        let value = strip_comment(value_raw).trim();
        if value.is_empty() { jobs_index = Some(index); }
        else if value == "{}" { return Ok(BTreeMap::new()); }
        else { return Err("expected a mapping with a 'jobs' key".to_string()); }
        break;
    }
    let Some(jobs_idx) = jobs_index else { return Err("expected a mapping with a 'jobs' key".to_string()); };
    let start = jobs_idx + 1;
    if start >= lines.len() || lines[start].indent == 0 {
        return Err("expected a mapping with a 'jobs' key".to_string());
    }
    let job_indent = lines[start].indent;
    let mut jobs = BTreeMap::new();
    let mut index = start;
    while index < lines.len() {
        let line = &lines[index];
        if line.indent < job_indent { break; }
        if line.indent != job_indent { index += 1; continue; }
        let Some((job_key, _)) = parse_key_value(line.text) else {
            return Err("expected a mapping with a 'jobs' key".to_string());
        };
        let body_start = index + 1;
        let mut end = body_start;
        while end < lines.len() && lines[end].indent > job_indent { end += 1; }
        jobs.insert(job_key, parse_job(&lines[body_start..end]));
        index = end;
    }
    Ok(jobs)
}
fn load(path: &Path) -> Result<BTreeMap<String, Job>, String> {
    let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    parse_jobs(&text).map_err(|error| format!("{}: {error}", path.display()))
}
fn gate_of(if_expr: &Option<String>) -> &str {
    if_expr.as_deref().unwrap_or("")
}
fn check_github(path: &Path) -> Result<Vec<String>, String> {
    let mut errors = Vec::new();
    let jobs = load(path)?;
    let missing: Vec<&str> = AUDIT_JOBS.iter().filter(|name| !jobs.contains_key(**name)).copied().collect();
    if !missing.is_empty() {
        errors.push(format!("github: missing audit jobs: {}", missing.join(", ")));
        return Ok(errors);
    }
    for name in AUDIT_JOBS {
        let job = match jobs.get(name) { Some(job) => job, None => continue };
        if gate_of(&job.if_expr).contains(SERVER_URL) {
            errors.push(format!("github: audit job '{name}' is skipped off GitHub"));
        }
        let mut sarif_seen = 0usize;
        for step in &job.steps {
            let condition = gate_of(&step.if_expr);
            let label = step.name.as_deref().unwrap_or("<unnamed>");
            if step.uses.as_deref().unwrap_or("").contains(SARIF_ACTION) {
                sarif_seen += 1;
                if !condition.contains(GITHUB_ONLY) {
                    errors.push(format!("github: SARIF step '{label}' in '{name}' must be GitHub-only"));
                }
            } else if condition.contains(SERVER_URL) {
                errors.push(format!("github: audit step '{label}' in '{name}' is skipped off GitHub"));
            }
        }
        if (name == "osv" || name == "secrets") && sarif_seen < 1 {
            errors.push(format!("github: job '{name}' has no SARIF upload to gate"));
        }
    }
    Ok(errors)
}
fn check_forgejo(path: &Path) -> Result<Vec<String>, String> {
    if !path.is_file() {
        return Ok(vec![format!("forgejo: missing mirror workflow {}", path.display())]);
    }
    let mut errors = Vec::new();
    let jobs = load(path)?;
    let missing: Vec<&str> = AUDIT_JOBS.iter().filter(|name| !jobs.contains_key(**name)).copied().collect();
    if !missing.is_empty() {
        errors.push(format!("forgejo: missing audit jobs: {}", missing.join(", ")));
    }
    for name in AUDIT_JOBS {
        let job = match jobs.get(name) { Some(job) => job, None => continue };
        if gate_of(&job.if_expr).contains(SERVER_URL) {
            errors.push(format!("forgejo: audit job '{name}' is gated on server_url"));
        }
        for step in &job.steps {
            if gate_of(&step.if_expr).contains(SERVER_URL) {
                let label = step.name.as_deref().unwrap_or("<unnamed>");
                errors.push(format!("forgejo: step '{label}' in '{name}' is gated on server_url"));
            }
        }
    }
    Ok(errors)
}
fn check_parity(gh_text: &str, fj_text: &str) -> Vec<String> {
    let mut errors = Vec::new();
    for (marker, label) in PARITY_MARKERS {
        for (host, text) in [("github", gh_text), ("forgejo", fj_text)] {
            if !text.contains(marker) {
                errors.push(format!("{host}: missing blocking audit '{label}' ({marker})"));
            }
        }
    }
    errors
}
fn check_no_secrets(gh_text: &str, fj_text: &str) -> Vec<String> {
    let mut errors = Vec::new();
    for (host, text) in [("github", gh_text), ("forgejo", fj_text)] {
        if text.contains("secrets.") {
            errors.push(format!("{host}: audit workflow must not reference secrets.*"));
        }
    }
    errors
}
fn collect(gh_path: &Path, fj_path: &Path) -> Result<Vec<String>, String> {
    let mut errors = check_github(gh_path)?;
    errors.extend(check_forgejo(fj_path)?);
    if gh_path.is_file() && fj_path.is_file() {
        let gh_text = fs::read_to_string(gh_path).map_err(|e| format!("{}: {e}", gh_path.display()))?;
        let fj_text = fs::read_to_string(fj_path).map_err(|e| format!("{}: {e}", fj_path.display()))?;
        errors.extend(check_parity(&gh_text, &fj_text));
        errors.extend(check_no_secrets(&gh_text, &fj_text));
    }
    Ok(errors)
}
struct TempCleanup { path: PathBuf }
impl Drop for TempCleanup {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.path); }
}
fn create_temp_dir() -> Result<PathBuf, String> {
    let base = env::temp_dir();
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    for attempt in 0..100u32 {
        let path = base.join(format!("gb-supply-chain-{}-{}-{}", process::id(), nanos, attempt));
        match fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(format!("{}: {error}", path.display())),
        }
    }
    Err("cannot create temporary directory".to_string())
}
fn run_self_test(gh_path: &Path, fj_path: &Path) -> Result<i32, String> {
    let tmp = create_temp_dir()?;
    let _cleanup = TempCleanup { path: tmp.clone() };
    let gh_copy = tmp.join("security.github.yml");
    let fj_copy = tmp.join("security.forgejo.yml");
    fs::copy(gh_path, &gh_copy).map_err(|e| format!("{}: {e}", gh_path.display()))?;
    fs::copy(fj_path, &fj_copy).map_err(|e| format!("{}: {e}", fj_path.display()))?;
    let baseline = collect(&gh_copy, &fj_copy)?;
    if !baseline.is_empty() {
        println!("self-test: clean manifests unexpectedly failed:");
        for error in baseline { println!("  {error}"); }
        return Ok(1);
    }
    let needle = "  supply-chain:\n    name: cargo-deny (advisories, bans, licenses, sources)\n";
    let text = fs::read_to_string(&gh_copy).map_err(|e| format!("{}: {e}", gh_copy.display()))?;
    if !text.contains(needle) {
        println!("self-test: cannot locate the supply-chain job fixture");
        return Ok(1);
    }
    let injected = format!("{needle}    if: ${{{{ {GITHUB_ONLY} }}}}\n");
    fs::write(&gh_copy, text.replacen(needle, &injected, 1))
        .map_err(|e| format!("{}: {e}", gh_copy.display()))?;
    let mutated = collect(&gh_copy, &fj_copy)?;
    let expected = "github: audit job 'supply-chain' is skipped off GitHub";
    if !mutated.iter().any(|error| error == expected) {
        println!("self-test: gate did not catch the injected non-GitHub skip");
        return Ok(1);
    }
    println!("self-test: clean manifests PASS, injected server_url skip detected PASS");
    Ok(0)
}
fn usage_error(message: &str) -> ExitCode {
    eprintln!("{USAGE}");
    eprintln!("check-supply-chain-gates: error: {message}");
    ExitCode::from(2)
}
fn print_help() {
    println!("{USAGE}\n\nProve the supply-chain audits run on BOTH CI hosts (#2744).\n\noptions:\n  -h, --help         show this help message and exit\n  --github GITHUB    GitHub workflow manifest to inspect\n  --forgejo FORGEJO  Forgejo mirror workflow manifest to inspect\n  --self-test        prove the gate fails closed");
}
fn run(args: &[String]) -> ExitCode {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut github = root.join(".github").join("workflows").join("security.yml");
    let mut forgejo = root.join(".forgejo").join("workflows").join("security.yml");
    let mut self_test = false;
    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--self-test" { self_test = true; }
        else if arg == "-h" || arg == "--help" { print_help(); return ExitCode::SUCCESS; }
        else if arg == "--github" || arg == "--forgejo" {
            index += 1;
            let Some(value) = args.get(index) else {
                return usage_error(&format!("argument {arg}: expected one argument"));
            };
            if arg == "--github" { github = PathBuf::from(value); } else { forgejo = PathBuf::from(value); }
        } else if let Some(value) = arg.strip_prefix("--github=") { github = PathBuf::from(value); }
        else if let Some(value) = arg.strip_prefix("--forgejo=") { forgejo = PathBuf::from(value); }
        else { return usage_error(&format!("unrecognized arguments: {arg}")); }
        index += 1;
    }
    if self_test {
        return match run_self_test(&github, &forgejo) {
            Ok(0) => ExitCode::SUCCESS,
            Ok(_) => ExitCode::FAILURE,
            Err(error) => { eprintln!("error: {error}"); ExitCode::FAILURE }
        };
    }
    let errors = match collect(&github, &forgejo) {
        Ok(errors) => errors,
        Err(error) => {
            eprintln!("error: cannot validate CI manifests: {error}");
            return ExitCode::FAILURE;
        }
    };
    if !errors.is_empty() {
        for error in &errors { println!("error: {error}"); }
        println!("\n{} supply-chain gate violation(s)", errors.len());
        return ExitCode::FAILURE;
    }
    println!("supply-chain gates: {} audit jobs, {} parity checks -- clean on GitHub and Forgejo", AUDIT_JOBS.len(), PARITY_MARKERS.len());
    ExitCode::SUCCESS
}
fn main() -> ExitCode { run(&env::args().skip(1).collect::<Vec<String>>()) }
