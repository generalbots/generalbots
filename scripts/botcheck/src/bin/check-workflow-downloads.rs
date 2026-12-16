//! Guard #2001: workflow file downloads must verify a SHA-256 digest.

use regex::Regex;
use std::collections::{BTreeSet, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

struct Rules {
    download: Regex,
    redirect: Regex,
    verify: Regex,
    run_header: Regex,
}

impl Rules {
    fn new() -> Result<Self, regex::Error> {
        Ok(Self {
            download: Regex::new(r#"\b(?:curl|wget)\b[^\n]*?(?:\s-o\s+|\s--output\s+|\s-O\s+)(?P<path>[^\s'"]+)"#)?,
            redirect: Regex::new(r#"\b(?:curl|wget)\b[^\n]*?>\s*(?P<path>[^\s'"]+)"#)?,
            verify: Regex::new(r"(?i)sha256sum\s+-c\b")?,
            run_header: Regex::new(r"^(\s*)run:\s*\|")?,
        })
    }
}

fn load_allowlist(path: &Path) -> HashSet<String> {
    let mut allowed = HashSet::new();
    let Ok(text) = fs::read_to_string(path) else { return allowed };
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(key) = line.split_whitespace().next() {
            allowed.insert(key.to_string());
        }
    }
    allowed
}

fn run_blocks(lines: &[String], header: &Regex) -> Vec<(usize, Vec<String>)> {
    let mut blocks = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let Some(caps) = header.captures(&lines[index]) else { index += 1; continue };
        let indent = caps.get(1).map(|m| m.as_str().len()).unwrap_or(0);
        let start = index + 2;
        let mut body = Vec::new();
        index += 1;
        while index < lines.len() {
            let line = &lines[index];
            let stripped = line.trim();
            let leading = line.len() - line.trim_start().len();
            if !stripped.is_empty() && leading <= indent {
                break;
            }
            body.push(line.clone());
            index += 1;
        }
        blocks.push((start, body));
    }
    blocks
}

fn problems_for_lines(workflow_name: &str, lines: &[String], rules: &Rules, allowlist: &HashSet<String>) -> Vec<String> {
    let mut problems = Vec::new();
    for (start, body) in run_blocks(lines, &rules.run_header) {
        let text = body.join("\n").replace("\\\n", " ");
        let mut targets: Vec<String> = Vec::new();
        for pattern in [&rules.download, &rules.redirect] {
            for caps in pattern.captures_iter(&text) {
                if let Some(path) = caps.name("path") {
                    let value = path.as_str().to_string();
                    if value != "/dev/null" && value != "-" {
                        targets.push(value);
                    }
                }
            }
        }
        if targets.is_empty() || rules.verify.is_match(&text) {
            continue;
        }
        let marker_name = Path::new(&targets[0]).file_name().and_then(|name| name.to_str()).unwrap_or("").to_string();
        let marker = format!("{workflow_name}:{marker_name}");
        if allowlist.contains(&marker) {
            continue;
        }
        let unique: BTreeSet<String> = targets.into_iter().collect();
        let joined = unique.into_iter().collect::<Vec<_>>().join(", ");
        problems.push(format!("{workflow_name}: step starting at line {start} downloads {joined} without `sha256sum -c`"));
    }
    problems
}

fn self_test(rules: &Rules) -> bool {
    let bad = vec![
        "      - run: |".to_string(),
        "          curl -fsSL https://example.test/tool -o /tmp/tool".to_string(),
    ];
    let good = vec![
        "      - run: |".to_string(),
        "          curl -fsSL https://example.test/tool -o /tmp/tool".to_string(),
        "          echo \"abc  /tmp/tool\" | sha256sum -c -".to_string(),
    ];
    let empty = HashSet::new();
    let bad_problems = problems_for_lines("probe.yml", &bad, rules, &empty);
    let good_problems = problems_for_lines("probe.yml", &good, rules, &empty);
    if bad_problems.is_empty() || !good_problems.is_empty() {
        eprintln!("check_workflow_downloads --self-test: FAIL");
        return false;
    }
    println!("check_workflow_downloads --self-test: OK");
    true
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let rules = Rules::new()?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let args: Vec<String> = env::args().skip(1).collect();
    let mut dir = root.join(".github/workflows");
    let mut allowlist_path = root.join("scripts/workflow_download_allowlist.txt");
    let mut selftest = false;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--self-test" => selftest = true,
            "--dir" => {
                index += 1;
                if let Some(value) = args.get(index) { dir = PathBuf::from(value); } else { return Ok(ExitCode::from(2)); }
            }
            "--allowlist" => {
                index += 1;
                if let Some(value) = args.get(index) { allowlist_path = PathBuf::from(value); } else { return Ok(ExitCode::from(2)); }
            }
            _ => return Ok(ExitCode::from(2)),
        }
        index += 1;
    }
    if selftest {
        return Ok(if self_test(&rules) { ExitCode::SUCCESS } else { ExitCode::FAILURE });
    }
    let mut workflows: Vec<PathBuf> = fs::read_dir(&dir)?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("yml"))
        .collect();
    workflows.sort();
    if workflows.is_empty() {
        eprintln!("check_workflow_downloads: no workflows under {}", dir.display());
        return Ok(ExitCode::from(2));
    }
    let allowlist = load_allowlist(&allowlist_path);
    let mut problems = Vec::new();
    for workflow in &workflows {
        let text = fs::read_to_string(workflow)?;
        let lines: Vec<String> = text.lines().map(str::to_string).collect();
        let name = workflow.to_string_lossy().to_string();
        problems.extend(problems_for_lines(&name, &lines, &rules, &allowlist));
    }
    if problems.is_empty() {
        println!("ok: every file download across {} workflow(s) is verified", workflows.len());
        Ok(ExitCode::SUCCESS)
    } else {
        eprintln!("unverified workflow downloads:");
        for problem in problems {
            eprintln!("  - {problem}");
        }
        eprintln!("Pin a literal digest (`echo \"<sha256>  <path>\" | sha256sum -c -`) or verify against the release's SHA256SUMS asset.");
        Ok(ExitCode::FAILURE)
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => { eprintln!("check-workflow-downloads: {error}"); ExitCode::FAILURE }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unverified_download_fails_and_verified_passes() -> Result<(), regex::Error> {
        let rules = Rules::new()?;
        let bad = vec!["      - run: |".to_string(), "          curl -fsSL https://example.test/x -o /tmp/x".to_string()];
        let good = vec!["      - run: |".to_string(), "          curl -fsSL https://example.test/x -o /tmp/x".to_string(), "          echo \"x  /tmp/x\" | sha256sum -c -".to_string()];
        let empty = HashSet::new();
        assert_eq!(problems_for_lines("probe.yml", &bad, &rules, &empty).len(), 1);
        assert!(problems_for_lines("probe.yml", &good, &rules, &empty).is_empty());
        Ok(())
    }
}
