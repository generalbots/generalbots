//! Guard #2310: no raw JSON.parse(localStorage...) reads in the UI.

use regex::Regex;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const ROOT: &str = "botui/ui";

fn scan_text(text: &str, pattern: &Regex) -> Vec<usize> {
    pattern
        .find_iter(text)
        .map(|matched| text[..matched.start()].bytes().filter(|&b| b == b'\n').count() + 1)
        .collect()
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
            let lower = path.to_string_lossy().to_lowercase();
            if !lower.ends_with(".html") && !lower.ends_with(".js") {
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
        for line in scan_text(&text, pattern) {
            println!("{relative}:{line}: raw JSON.parse(localStorage...) — use gbStoreGet( instead");
            violations += 1;
        }
    }
    if violations > 0 {
        println!("\n{violations} raw localStorage read(s); the suite reader is gbStoreGet(key, fallback).");
    } else {
        println!("no raw JSON.parse(localStorage...) reads");
    }
    Ok(violations)
}

fn list_sites(root: &Path, pattern: &Regex) -> Result<(), Box<dyn std::error::Error>> {
    let mut total = 0usize;
    for path in candidates(root)? {
        let Ok(text) = fs::read_to_string(&path) else { continue };
        let relative = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
        for line in scan_text(&text, pattern) {
            println!("{relative}:{line}");
            total += 1;
        }
    }
    println!("\n{total} site(s)");
    Ok(())
}

fn self_test(pattern: &Regex) -> bool {
    let bad = [
        "var a = JSON.parse(localStorage.getItem(\"k\") || \"[]\");",
        "var b = JSON.parse(window.localStorage.getItem(k));",
        "var c = JSON.parse(localStorage['k']);",
    ];
    let good = [
        "var a = gbStoreGet(\"k\", []);",
        "var b = JSON.parse(payload);",
        "localStorage.setItem('k', JSON.stringify(v));",
    ];
    let mut failures = 0;
    for line in bad {
        if scan_text(line, pattern).is_empty() {
            println!("self-test: missed {line}");
            failures += 1;
        }
    }
    for line in good {
        if !scan_text(line, pattern).is_empty() {
            println!("self-test: false positive on {line}");
            failures += 1;
        }
    }
    if failures > 0 { false } else { println!("self-test ok"); true }
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let pattern = Regex::new(r"JSON\.parse\(\s*(?:window\.)?localStorage\s*(?:\.\s*getItem\s*\(|\[)")?;
    let default_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut root = default_root;
    let mut check_flag = false;
    let mut list_flag = false;
    let mut selftest = false;
    let args: Vec<String> = env::args().skip(1).collect();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--check" => check_flag = true,
            "--list" => list_flag = true,
            "--self-test" => selftest = true,
            "--root" => {
                index += 1;
                if let Some(value) = args.get(index) { root = PathBuf::from(value); } else { return Ok(ExitCode::from(2)); }
            }
            _ => return Ok(ExitCode::from(2)),
        }
        index += 1;
    }
    if !check_flag && !list_flag && !selftest {
        eprintln!("Usage: check-storage-reads [--check] [--list] [--self-test] [--root PATH]");
        return Ok(ExitCode::from(2));
    }
    let mut failed = false;
    if selftest && !self_test(&pattern) { failed = true; }
    if list_flag { list_sites(&root, &pattern)?; }
    if check_flag && check(&root, &pattern)? > 0 { failed = true; }
    Ok(if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS })
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => { eprintln!("check-storage-reads: {error}"); ExitCode::FAILURE }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_raw_storage_reads_only() -> Result<(), regex::Error> {
        let pattern = Regex::new(r"JSON\.parse\(\s*(?:window\.)?localStorage\s*(?:\.\s*getItem\s*\(|\[)")?;
        assert_eq!(scan_text("var a = JSON.parse(localStorage.getItem('k'));", &pattern).len(), 1);
        assert!(scan_text("var a = gbStoreGet('k', []);", &pattern).is_empty());
        Ok(())
    }
}
