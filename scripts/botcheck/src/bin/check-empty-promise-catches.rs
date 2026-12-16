//! Guard #2333: empty promise `.catch(...) {}` handlers in suite JavaScript.

use regex::Regex;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const ROOT: &str = "botui/ui/suite";

fn pattern() -> Result<Regex, regex::Error> {
    Regex::new(r"\.catch\(\s*(?:function\s*\([^)]*\)|\([^)]*\)|[A-Za-z_$]\w*)\s*(?:=>)?\s*\{\s*\}\s*\)")
}

fn scan_text(text: &str, pattern: &Regex) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    for matched in pattern.find_iter(text) {
        let line = text[..matched.start()].bytes().filter(|&b| b == b'\n').count() + 1;
        let snippet: String = matched.as_str().split_whitespace().collect::<Vec<_>>().join(" ");
        let snippet: String = snippet.chars().take(140).collect();
        found.push((line, snippet));
    }
    found
}

fn collect(dir: &Path, files: &mut Vec<PathBuf>) -> Result<(), Box<dyn std::error::Error>> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect(&path, files)?;
        } else if path.is_file() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
            let lower = name.to_lowercase();
            if !lower.ends_with(".js") || lower.ends_with(".orig") {
                continue;
            }
            let parts: Vec<String> = path.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect();
            if parts.iter().any(|part| part == "vendor" || part == "node_modules") {
                continue;
            }
            files.push(path);
        }
    }
    Ok(())
}

fn candidates(root: &Path) -> Result<Vec<PathBuf>, Box<dyn std::error::Error>> {
    let mut files = Vec::new();
    collect(&root.join(ROOT), &mut files)?;
    files.sort();
    Ok(files)
}

fn check(root: &Path, pattern: &Regex) -> Result<usize, Box<dyn std::error::Error>> {
    let mut violations = 0usize;
    for path in candidates(root)? {
        let Ok(text) = fs::read_to_string(&path) else {
            eprintln!("warning: cannot read {}", path.display());
            continue;
        };
        let relative = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
        for (line, snippet) in scan_text(&text, pattern) {
            println!("{relative}:{line}: empty promise .catch handler\n    {snippet}");
            violations += 1;
        }
    }
    if violations > 0 {
        println!("\n{violations} empty promise .catch handler(s) found.");
    } else {
        println!("no empty promise .catch handlers");
    }
    Ok(violations)
}

fn list_sites(root: &Path, pattern: &Regex) -> Result<(), Box<dyn std::error::Error>> {
    let mut total = 0usize;
    for path in candidates(root)? {
        let Ok(text) = fs::read_to_string(&path) else { continue };
        let relative = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
        for (line, snippet) in scan_text(&text, pattern) {
            println!("{relative}:{line}: {snippet}");
            total += 1;
        }
    }
    println!("\n{total} site(s)");
    Ok(())
}

fn self_test(pattern: &Regex) -> bool {
    let good = [
        "promise.catch(function (err) { console.debug(err); });",
        "promise.catch((e) => { /* best-effort */ log(e); })",
        "promise.catch(e => { handle(e); })",
        "promise.catch(function () { /* intentional: documented */ console.warn('x'); })",
    ];
    let bad = [
        "promise.catch(function () {})",
        "promise.catch(() => {})",
        "promise.catch((e) => { })",
        "promise.catch(function (err) {   })",
        "promise.catch(err => {})",
    ];
    let mut failures = 0;
    for sample in good {
        if !scan_text(sample, pattern).is_empty() {
            println!("self-test: false positive on {sample}");
            failures += 1;
        }
    }
    for sample in bad {
        if scan_text(sample, pattern).is_empty() {
            println!("self-test: missed violation in {sample}");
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
    let pattern = pattern()?;
    let default_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let args: Vec<String> = env::args().skip(1).collect();
    let mut root = default_root;
    let mut check_flag = false;
    let mut list_flag = false;
    let mut selftest = false;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--check" => check_flag = true,
            "--list" => list_flag = true,
            "--self-test" => selftest = true,
            "--root" => {
                index += 1;
                if let Some(value) = args.get(index) {
                    root = PathBuf::from(value);
                } else {
                    return Ok(ExitCode::from(2));
                }
            }
            _ => return Ok(ExitCode::from(2)),
        }
        index += 1;
    }
    if !check_flag && !list_flag && !selftest {
        eprintln!("Usage: check-empty-promise-catches [--check] [--list] [--self-test] [--root PATH]");
        return Ok(ExitCode::from(2));
    }
    let mut failed = false;
    if selftest && !self_test(&pattern) {
        failed = true;
    }
    if list_flag {
        list_sites(&root, &pattern)?;
    }
    if check_flag && check(&root, &pattern)? > 0 {
        failed = true;
    }
    Ok(if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS })
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("check-empty-promise-catches: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_empty_handlers_only() -> Result<(), regex::Error> {
        let pattern = pattern()?;
        assert_eq!(scan_text("promise.catch(err => {})", &pattern).len(), 1);
        assert!(scan_text("promise.catch(err => { log(err); })", &pattern).is_empty());
        Ok(())
    }
}
