//! Guard #2744: security audit jobs must run on both GitHub and Forgejo.

use regex::Regex;
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const AUDIT_JOBS: [&str; 6] = ["supply-chain", "osv", "secrets", "python", "sbom", "workflow-lint"];
const DEFAULT_WORKFLOW: &str = ".github/workflows/security.yml";

fn job_conditions(text: &str, header: &Regex) -> BTreeMap<String, Vec<String>> {
    let mut conditions: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut current: Option<String> = None;
    for raw in text.lines() {
        if let Some(found) = header.captures(raw) {
            if let Some(name) = found.get(1) {
                current = Some(name.as_str().to_string());
                conditions.entry(name.as_str().to_string()).or_default();
            }
            continue;
        }
        if let Some(name) = &current {
            if raw.starts_with("    if:") {
                conditions.entry(name.clone()).or_default().push(raw.trim().to_string());
            }
        }
    }
    conditions
}

fn problems(conditions: &BTreeMap<String, Vec<String>>) -> Vec<String> {
    let mut found = Vec::new();
    for name in AUDIT_JOBS {
        let gated = conditions
            .get(name)
            .map(|values| values.iter().filter(|value| value.contains("github.server_url")).collect::<Vec<_>>())
            .unwrap_or_default();
        if let Some(value) = gated.first() {
            found.push(format!("{name}: audit job is host-gated: {value}"));
        }
        if !conditions.contains_key(name) {
            found.push(format!("{name}: audit job is missing from security.yml"));
        }
    }
    found
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let regex = Regex::new(r"^  ([A-Za-z0-9_-]+):\s*$")?;
    let default_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let args: Vec<String> = env::args().skip(1).collect();
    let mut workflow = default_root.join(DEFAULT_WORKFLOW);
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--workflow" => {
                index += 1;
                if let Some(value) = args.get(index) {
                    workflow = PathBuf::from(value);
                } else {
                    return Ok(ExitCode::from(2));
                }
            }
            _ => return Ok(ExitCode::from(2)),
        }
        index += 1;
    }
    let text = fs::read_to_string(&workflow)?;
    let issues = problems(&job_conditions(&text, &regex));
    if issues.is_empty() {
        println!("All {} security audit jobs are host-neutral", AUDIT_JOBS.len());
        Ok(ExitCode::SUCCESS)
    } else {
        println!("Security audit jobs must run on GitHub and Forgejo (#2744):");
        for issue in issues {
            println!("  - {issue}");
        }
        Ok(ExitCode::FAILURE)
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("check-security-workflow-host-neutral: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_host_gated_and_missing_jobs() -> Result<(), regex::Error> {
        let regex = Regex::new(r"^  ([A-Za-z0-9_-]+):\s*$")?;
        let text = "jobs:\n  supply-chain:\n    if: github.server_url == 'https://github.com'\n  osv:\n    runs-on: ubuntu-latest\n";
        let issues = problems(&job_conditions(text, &regex));
        assert!(issues.iter().any(|issue| issue.contains("supply-chain: audit job is host-gated")));
        assert!(issues.iter().any(|issue| issue.contains("secrets: audit job is missing")));
        Ok(())
    }
}
