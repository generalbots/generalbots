//! Guard #1726: reject mutable GitHub Actions references.

use regex::Regex;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const REF_ALLOWLIST: [&str; 1] = ["dtolnay/rust-toolchain"];

struct Patterns {
    uses: Regex,
    sha: Regex,
    digest: Regex,
    cancel: Regex,
}

impl Patterns {
    fn new() -> Result<Self, regex::Error> {
        Ok(Self {
            uses: Regex::new(r"^(?P<indent>\s*)(?:-\s+)?uses:\s*(?P<ref>\S+)\s*(?P<comment>#.*)?$")?,
            sha: Regex::new(r"^[0-9a-f]{40}$")?,
            digest: Regex::new(r"@sha256:[0-9a-f]{64}$")?,
            cancel: Regex::new(r"(?m)^\s+cancel-in-progress:\s*true\s*(#.*)?$")?,
        })
    }
}

fn short(text: &str, width: usize) -> String {
    let count = text.chars().count();
    if count <= width {
        text.to_string()
    } else {
        let mut out: String = text.chars().take(width.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn check_uses(path: &str, lineno: usize, reference: &str, comment: &str, patterns: &Patterns, errors: &mut Vec<String>, warnings: &mut Vec<String>) {
    let where_ = format!("{path}:{lineno}");
    if reference.starts_with("./") || reference.starts_with(".\\") {
        return;
    }
    if reference.starts_with("docker://") {
        if !patterns.digest.is_match(reference) {
            errors.push(format!("{where_}: `uses: {}` must pin the image by digest (docker://repo/image@sha256:<64 hex>), not by a mutable tag", short(reference, 60)));
        }
        return;
    }
    let Some((action, version)) = reference.rsplit_once('@') else {
        errors.push(format!("{where_}: `uses: {}` has no `@<commit sha>` ref", short(reference, 60)));
        return;
    };
    if REF_ALLOWLIST.contains(&action) {
        return;
    }
    if patterns.sha.is_match(version) {
        if comment.is_empty() {
            warnings.push(format!("{where_}: `uses: {}` is SHA-pinned but has no trailing `# vX.Y.Z` comment; humans cannot tell what it is", short(reference, 60)));
        }
        return;
    }
    errors.push(format!("{where_}: `uses: {}` is pinned to a mutable ref `{version}`; use the 40-character commit SHA of the release (e.g. `uses: actions/checkout@11d5960a326750d5838078e36cf38b85af677262 # v4.2.2`)", short(reference, 60)));
}

fn check_privileged_triggers(path: &str, lines: &[String], errors: &mut Vec<String>) {
    for (index, raw) in lines.iter().enumerate() {
        let stripped = raw.trim();
        let number = index + 1;
        if stripped == "pull_request_target:" || stripped.starts_with("pull_request_target: ") {
            errors.push(format!("{path}:{number}: `pull_request_target` runs with the base repo's secrets and token; use `pull_request` and split privileged work into a separate `workflow_run` workflow"));
        }
        if stripped.contains("github.event.pull_request.head.sha") || stripped.contains("github.event.pull_request.head.ref") {
            errors.push(format!("{path}:{number}: checking out the pull-request head is only safe in an unprivileged `pull_request` workflow"));
        }
    }
}

fn check_codeql_concurrency(path: &str, lines: &[String], patterns: &Patterns, errors: &mut Vec<String>) {
    let text = lines.join("\n");
    if !text.contains("github/codeql-action/init") && !text.contains("github/codeql-action/analyze") {
        return;
    }
    let has_block = lines.iter().any(|line| line.starts_with("concurrency:"));
    let has_cancel = patterns.cancel.is_match(&text);
    if !(has_block && has_cancel) {
        errors.push(format!("{path}: CodeQL workflow without `concurrency` + `cancel-in-progress: true`; back-to-back pushes would run two analyses in parallel (#2000)"));
    }
}

fn collect_actions(dir: &Path, files: &mut Vec<PathBuf>) -> Result<(), Box<dyn std::error::Error>> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_actions(&path, files)?;
        } else if path.is_file() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name == "action.yml" || name == "action.yaml" {
                files.push(path);
            }
        }
    }
    Ok(())
}

fn self_test(patterns: &Patterns) -> bool {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    check_uses("probe.yml", 1, "actions/checkout@v4", "", patterns, &mut errors, &mut warnings);
    if errors.is_empty() {
        eprintln!("check_workflow_pinning --self-test: mutable tag was not rejected");
        return false;
    }
    errors.clear();
    check_uses("probe.yml", 1, "actions/checkout@11d5960a326750d5838078e36cf38b85af677262", "# v4.2.2", patterns, &mut errors, &mut warnings);
    if !errors.is_empty() {
        eprintln!("check_workflow_pinning --self-test: SHA-pinned action was rejected");
        return false;
    }
    errors.clear();
    check_uses("probe.yml", 1, "docker://alpine:3.20", "", patterns, &mut errors, &mut warnings);
    if errors.is_empty() {
        eprintln!("check_workflow_pinning --self-test: mutable docker tag was not rejected");
        return false;
    }
    println!("check_workflow_pinning --self-test: OK");
    true
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let patterns = Patterns::new()?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--self-test") {
        return Ok(if self_test(&patterns) { ExitCode::SUCCESS } else { ExitCode::FAILURE });
    }
    if args.iter().any(|arg| arg.starts_with("--")) {
        return Ok(ExitCode::from(2));
    }
    let workflows_dir = root.join(".github/workflows");
    let actions_dir = root.join(".github/actions");
    if !workflows_dir.is_dir() {
        println!("no .github/workflows directory; nothing to check");
        return Ok(ExitCode::SUCCESS);
    }
    let mut files: Vec<PathBuf> = fs::read_dir(&workflows_dir)?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| matches!(path.extension().and_then(|e| e.to_str()), Some("yml" | "yaml")))
        .collect();
    files.sort();
    let mut action_files = Vec::new();
    collect_actions(&actions_dir, &mut action_files)?;
    action_files.sort();
    let mut targets: Vec<(PathBuf, bool)> = files.into_iter().map(|path| (path, true)).collect();
    targets.extend(action_files.into_iter().map(|path| (path, false)));
    if targets.is_empty() {
        println!("no workflow or composite-action files under .github/workflows / .github/actions");
        return Ok(ExitCode::SUCCESS);
    }
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let mut pinned = 0usize;
    for (path, is_workflow) in &targets {
        let text = fs::read_to_string(path)?;
        let lines: Vec<String> = text.lines().map(str::to_string).collect();
        let display = path.strip_prefix(&root).unwrap_or(path).to_string_lossy().replace('\\', "/");
        if *is_workflow {
            check_privileged_triggers(&display, &lines, &mut errors);
            check_codeql_concurrency(&display, &lines, &patterns, &mut errors);
        }
        for (index, raw) in lines.iter().enumerate() {
            let Some(caps) = patterns.uses.captures(raw) else { continue };
            let reference = caps.name("ref").map(|m| m.as_str().trim().trim_matches(|c| c == '\'' || c == '"').to_string()).unwrap_or_default();
            let comment = caps.name("comment").map(|m| m.as_str().trim().to_string()).unwrap_or_default();
            let before = errors.len();
            check_uses(&display, index + 1, &reference, &comment, &patterns, &mut errors, &mut warnings);
            if errors.len() == before {
                pinned += 1;
            }
        }
    }
    for warning in &warnings {
        println!("warning: {warning}");
    }
    for error in &errors {
        println!("error: {error}");
    }
    if !errors.is_empty() {
        println!("\n{} workflow policy violation(s) in {} file(s)", errors.len(), targets.len());
        Ok(ExitCode::FAILURE)
    } else {
        println!("ok: {pinned} action reference(s) across {} workflow/action file(s) are pinned", targets.len());
        Ok(ExitCode::SUCCESS)
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => { eprintln!("check-workflow-pinning: {error}"); ExitCode::FAILURE }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_mutable_refs_and_flags_privileged_triggers() -> Result<(), regex::Error> {
        let patterns = Patterns::new()?;
        let mut errors = Vec::new();
        let mut warnings = Vec::new();
        check_uses("probe.yml", 1, "actions/checkout@v4", "", &patterns, &mut errors, &mut warnings);
        assert_eq!(errors.len(), 1);
        let lines = vec!["on:".to_string(), "  pull_request_target:".to_string()];
        let mut trigger_errors = Vec::new();
        check_privileged_triggers("probe.yml", &lines, &mut trigger_errors);
        assert_eq!(trigger_errors.len(), 1);
        Ok(())
    }
}
