//! Guard #2340: deprecated web APIs outside the shared helpers.

use regex::Regex;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

struct Rules {
    patterns: Vec<(&'static str, Regex, &'static str)>,
}

impl Rules {
    fn new() -> Result<Self, regex::Error> {
        Ok(Self {
            patterns: vec![
                ("document.write", Regex::new(r"document\s*\.\s*write\s*\(")?, "document.write is legacy — build DOM, or use gbPrintHtml() for print views"),
                ("substr", Regex::new(r"\.\s*substr\s*\(")?, "String#substr is deprecated — use slice()/substring()"),
                ("execCommand", Regex::new(r"\bexecCommand\s*\(")?, "raw document.execCommand — go through gbFormat() in js/gb-shared.js"),
            ],
        })
    }

    fn scan(&self, text: &str) -> Vec<(usize, String, &'static str)> {
        let mut found = Vec::new();
        for (name, pattern, hint) in &self.patterns {
            for matched in pattern.find_iter(text) {
                let line = text[..matched.start()].bytes().filter(|&b| b == b'\n').count() + 1;
                found.push((line, (*name).to_string(), *hint));
            }
        }
        found.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        found
    }
}

fn collect(root: &Path, dir: &Path, files: &mut Vec<PathBuf>) -> Result<(), Box<dyn std::error::Error>> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect(root, &path, files)?;
        } else if path.is_file() {
            let lower = path.to_string_lossy().to_lowercase();
            if !lower.ends_with(".html") && !lower.ends_with(".js") {
                continue;
            }
            let relative = path.strip_prefix(root).unwrap_or(&path);
            let parts: Vec<String> = relative.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect();
            if parts.iter().any(|part| part == "vendor" || part == "node_modules") {
                continue;
            }
            let rel = relative.to_string_lossy().replace('\\', "/");
            if rel == "botui/ui/suite/js/gb-shared_a.js"
                || rel == "botui/ui/suite/js/gb-shared_b.js"
                || rel == "botui/ui/suite/settings/index.html"
            {
                continue;
            }
            files.push(path);
        }
    }
    Ok(())
}

fn candidates(root: &Path) -> Result<Vec<PathBuf>, Box<dyn std::error::Error>> {
    let mut files = Vec::new();
    collect(root, &root.join("botui/ui"), &mut files)?;
    files.sort();
    Ok(files)
}

fn check(root: &Path, rules: &Rules) -> Result<usize, Box<dyn std::error::Error>> {
    let mut violations = 0usize;
    for path in candidates(root)? {
        let Ok(text) = fs::read_to_string(&path) else {
            eprintln!("warning: cannot read {}", path.display());
            continue;
        };
        let relative = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
        for (line, name, hint) in rules.scan(&text) {
            println!("{relative}:{line}: {name} — {hint}");
            violations += 1;
        }
    }
    if violations > 0 {
        println!("\n{violations} deprecated API use(s) outside js/gb-shared_a.js.");
    } else {
        println!("no deprecated web API usage");
    }
    Ok(violations)
}

fn list_sites(root: &Path, rules: &Rules) -> Result<(), Box<dyn std::error::Error>> {
    let mut total = 0usize;
    for path in candidates(root)? {
        let Ok(text) = fs::read_to_string(&path) else { continue };
        let relative = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
        for (line, name, _) in rules.scan(&text) {
            println!("{relative}:{line}: {name}");
            total += 1;
        }
    }
    println!("\n{total} site(s)");
    Ok(())
}

fn self_test(rules: &Rules) -> bool {
    let bad = [
        "win.document.write(\"<p>hi</p>\");",
        "var s = value.substr(2, 4);",
        "document.execCommand(\"bold\");",
    ];
    let good = ["var s = value.slice(2, 6);", "gbFormat(\"bold\");", "gbPrintHtml(html);"];
    let mut failures = 0;
    for line in bad {
        if rules.scan(line).is_empty() {
            println!("self-test: missed {line}");
            failures += 1;
        }
    }
    for line in good {
        if !rules.scan(line).is_empty() {
            println!("self-test: false positive on {line}");
            failures += 1;
        }
    }
    if failures > 0 {
        false
    } else {
        println!("self-test ok");
        true
    }
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let rules = Rules::new()?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let args: Vec<String> = env::args().skip(1).collect();
    let mut check_flag = false;
    let mut list_flag = false;
    let mut selftest = false;
    let mut scan_root = root;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--check" => check_flag = true,
            "--list" => list_flag = true,
            "--self-test" => selftest = true,
            "--root" => {
                index += 1;
                if let Some(value) = args.get(index) {
                    scan_root = PathBuf::from(value);
                } else {
                    return Ok(ExitCode::from(2));
                }
            }
            _ => return Ok(ExitCode::from(2)),
        }
        index += 1;
    }
    if !check_flag && !list_flag && !selftest {
        eprintln!("Usage: check-deprecated-web-apis [--check] [--list] [--self-test] [--root PATH]");
        return Ok(ExitCode::from(2));
    }
    let mut status = ExitCode::SUCCESS;
    if selftest && !self_test(&rules) {
        status = ExitCode::FAILURE;
    }
    if list_flag {
        list_sites(&scan_root, &rules)?;
    }
    if check_flag && check(&scan_root, &rules)? > 0 {
        status = ExitCode::FAILURE;
    }
    Ok(status)
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("check-deprecated-web-apis: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catches_deprecated_calls_and_allows_replacements() -> Result<(), regex::Error> {
        let rules = Rules::new()?;
        assert_eq!(rules.scan("document.execCommand(\"bold\");").len(), 1);
        assert!(rules.scan("gbFormat(\"bold\"); gbPrintHtml(html); value.slice(1);").is_empty());
        Ok(())
    }
}
