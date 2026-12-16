//! Guard #2126: incus only, spawned through SafeCommand.

use regex::Regex;
use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const ALLOWLIST: &str = "scripts/container_runtime_allowlist.txt";
const SKIP_DIRS: [&str; 5] = [".git", "target", "node_modules", "dist", "botserver-installers"];
const RULES: [&str; 2] = ["runtime-lxc", "direct-incus"];
const MAX_REPORTED: usize = 60;

fn callee_kind(callee: &str) -> &'static str {
    if callee.ends_with("SafeCommand") {
        "safe"
    } else if callee.ends_with("CommandBuilder") {
        "pty-builder"
    } else if callee == "Command" || callee.ends_with("::Command") {
        "raw"
    } else {
        "other"
    }
}

fn scan_text(text: &str, pattern: &Regex) -> Vec<(String, usize, String)> {
    let mut violations = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("//") || trimmed.starts_with("/*") || trimmed.starts_with('*') {
            continue;
        }
        for caps in pattern.captures_iter(line) {
            let Some(callee) = caps.get(1) else { continue };
            let Some(runtime_match) = caps.get(2) else { continue };
            let runtime = runtime_match.as_str();
            let kind = callee_kind(callee.as_str());
            if matches!(runtime, "lxc" | "lxd" | "lxc-execute") {
                violations.push(("runtime-lxc".to_string(), index + 1, line.trim().to_string()));
            } else if runtime == "incus" && kind == "raw" {
                violations.push(("direct-incus".to_string(), index + 1, line.trim().to_string()));
            }
        }
    }
    violations
}

fn walk(root: &Path, dir: &Path, files: &mut Vec<PathBuf>) -> Result<(), Box<dyn std::error::Error>> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
        if path.is_dir() {
            if SKIP_DIRS.contains(&name.as_str()) {
                continue;
            }
            walk(root, &path, files)?;
        } else if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("rs") {
            if let Ok(relative) = path.strip_prefix(root) {
                files.push(relative.to_path_buf());
            }
        }
    }
    Ok(())
}

fn rust_sources(root: &Path) -> Result<Vec<PathBuf>, Box<dyn std::error::Error>> {
    let mut files = Vec::new();
    walk(root, root, &mut files)?;
    files.sort();
    Ok(files)
}

fn load_allowlist(root: &Path) -> (BTreeSet<String>, Vec<String>) {
    let path = root.join(ALLOWLIST);
    let mut entries = BTreeSet::new();
    let mut problems = Vec::new();
    let Ok(text) = fs::read_to_string(&path) else { return (entries, problems) };
    for (index, raw) in text.lines().enumerate() {
        let line = raw.split_once('#').map(|(head, _)| head).unwrap_or(raw).trim();
        if line.is_empty() {
            continue;
        }
        let Some((rule, target)) = line.split_once(':') else {
            problems.push(format!("{ALLOWLIST}:{}: expected '<rule>:<path>', got '{raw}'", index + 1));
            continue;
        };
        if !RULES.contains(&rule) || target.is_empty() {
            problems.push(format!("{ALLOWLIST}:{}: expected '<rule>:<path>', got '{raw}'", index + 1));
            continue;
        }
        entries.insert(format!("{rule}:{target}"));
    }
    (entries, problems)
}

fn check(root: &Path, pattern: &Regex) -> Result<usize, Box<dyn std::error::Error>> {
    let (allowed, mut problems) = load_allowlist(root);
    let mut found = Vec::new();
    let mut hit_entries = BTreeSet::new();
    for source in rust_sources(root)? {
        let relative = source.to_string_lossy().replace('\\', "/");
        let Ok(text) = fs::read_to_string(root.join(&source)) else {
            problems.push(format!("{relative}: cannot read"));
            continue;
        };
        for (rule, number, line) in scan_text(&text, pattern) {
            let entry = format!("{rule}:{relative}");
            if allowed.contains(&entry) {
                hit_entries.insert(entry);
                continue;
            }
            found.push(format!("{relative}:{number}: [{rule}] {line}"));
        }
    }
    for entry in allowed.difference(&hit_entries) {
        problems.push(format!("{ALLOWLIST}: stale entry '{entry}' — the violation is gone, delete the line"));
    }
    for problem in &problems {
        eprintln!("{problem}");
    }
    if !found.is_empty() {
        for item in found.iter().take(MAX_REPORTED) {
            eprintln!("{item}");
        }
        if found.len() > MAX_REPORTED {
            eprintln!("... and {} more", found.len() - MAX_REPORTED);
        }
        eprintln!("Container runtime: use `incus` and spawn it through SafeCommand (AGENTS.md, Containers).");
    }
    if !found.is_empty() || !problems.is_empty() {
        Ok(1)
    } else {
        println!("container runtime gate: clean (incus only, via SafeCommand)");
        Ok(0)
    }
}

fn self_test(pattern: &Regex) -> bool {
    let samples: [(&str, &str, Vec<&str>); 7] = [
        ("raw lxc", "let c = tokio::process::Command::new(\"lxc\");", vec!["runtime-lxc"]),
        ("guarded lxc", "let c = SafeCommand::new(\"lxc\")?;", vec!["runtime-lxc"]),
        ("guarded lxd", "let c = SafeCommand::new(\"lxd\")?;", vec!["runtime-lxc"]),
        ("lxc-execute", "SafeCommand::new(\"lxc-execute\")?", vec!["runtime-lxc"]),
        ("pty lxc", "portable_pty::CommandBuilder::new(\"lxc\")", vec!["runtime-lxc"]),
        ("direct incus", "std::process::Command::new(\"incus\")", vec!["direct-incus"]),
        ("tokio incus", "tokio::process::Command::new(\"incus\")", vec!["direct-incus"]),
    ];
    let accepted = [
        ("guarded incus", "SafeCommand::new(\"incus\")?"),
        ("pty incus", "portable_pty::CommandBuilder::new(\"incus\")"),
        ("comment", "// Command::new(\"lxc\") bypass (#2126)"),
    ];
    let mut failures = 0;
    for (name, source, expected) in samples {
        let rules: Vec<String> = scan_text(source, pattern).into_iter().map(|(rule, _, _)| rule).collect();
        let expected: Vec<String> = expected.into_iter().map(str::to_string).collect();
        if rules != expected {
            eprintln!("self-test: {name}: expected {expected:?}, got {rules:?}");
            failures += 1;
        }
    }
    for (name, source) in accepted {
        let rules = scan_text(source, pattern);
        if !rules.is_empty() {
            eprintln!("self-test: {name}: expected no violation, got {rules:?}");
            failures += 1;
        }
    }
    if failures > 0 {
        false
    } else {
        println!("container runtime gate: self-test passed");
        true
    }
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let pattern = Regex::new(r#"([A-Za-z_][A-Za-z0-9_:]*)\s*::new\(\s*"(lxc|lxd|lxc-execute|incus)"\s*\)"#)?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|arg| arg != "--check" && arg != "--self-test") {
        return Ok(ExitCode::from(2));
    }
    if args.iter().any(|arg| arg == "--self-test") {
        return Ok(if self_test(&pattern) { ExitCode::SUCCESS } else { ExitCode::FAILURE });
    }
    Ok(if check(&root, &pattern)? > 0 { ExitCode::FAILURE } else { ExitCode::SUCCESS })
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => { eprintln!("check-container-runtime: {error}"); ExitCode::FAILURE }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_raw_lxc_and_direct_incus() -> Result<(), regex::Error> {
        let pattern = Regex::new(r#"([A-Za-z_][A-Za-z0-9_:]*)\s*::new\(\s*"(lxc|lxd|lxc-execute|incus)"\s*\)"#)?;
        assert_eq!(scan_text("let c = std::process::Command::new(\"incus\");", &pattern).len(), 1);
        assert!(scan_text("let c = SafeCommand::new(\"incus\")?;", &pattern).is_empty());
        Ok(())
    }
}
