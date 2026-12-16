//! Guard #2304: no direct console.log in shipped suite JavaScript.

use regex::Regex;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const ROOT: &str = "botui/ui/suite";
const ALLOWED: &str = "botui/ui/suite/js/gb-shared.js";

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
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
            let lower = name.to_lowercase();
            if !lower.ends_with(".js") || lower.ends_with(".orig") {
                continue;
            }
            let parts: Vec<String> = path.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect();
            if parts.iter().any(|part| part == "vendor" || part == "node_modules" || part == "tests") {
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
        let relative = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
        if relative == ALLOWED {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            eprintln!("warning: cannot read {}", path.display());
            continue;
        };
        for line in scan_text(&text, pattern) {
            println!("{relative}:{line}: console.log call; use gbLog.debug/warn/error");
            violations += 1;
        }
    }
    if violations > 0 {
        println!("\n{violations} console.log call(s); use gbLog.debug (GB_DEBUG-gated) or gbLog.warn/error.");
    } else {
        println!("no direct console.log calls in suite JS (outside vendor/.orig/wrapper)");
    }
    Ok(violations)
}

fn list_sites(root: &Path, pattern: &Regex) -> Result<(), Box<dyn std::error::Error>> {
    let mut total = 0usize;
    for path in candidates(root)? {
        let relative = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
        if relative == ALLOWED {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else { continue };
        for line in scan_text(&text, pattern) {
            println!("{relative}:{line}");
            total += 1;
        }
    }
    println!("\n{total} site(s)");
    Ok(())
}

fn self_test(pattern: &Regex) -> bool {
    let bad = ["console.log(\"x\")", "console.log (a,b)", "if (x) console.log(x);"];
    let good = ["gbLog.debug(\"x\")", "console.warn(\"x\")", "console.error(\"x\")", "// console.log mentioned in text"];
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
    if failures > 0 {
        false
    } else {
        println!("self-test ok");
        true
    }
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let pattern = Regex::new(r"\bconsole\.log\s*\(")?;
    let default_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let args: Vec<String> = env::args().skip(1).collect();
    let mut root = default_root;
    let mut mode = "check";
    let mut selftest = false;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--root" => {
                index += 1;
                if let Some(value) = args.get(index) {
                    root = PathBuf::from(value);
                } else {
                    return Ok(ExitCode::from(2));
                }
            }
            "--list" => mode = "list",
            "--self-test" => selftest = true,
            "--check" => mode = "check",
            _ => return Ok(ExitCode::from(2)),
        }
        index += 1;
    }
    if selftest {
        return Ok(if self_test(&pattern) { ExitCode::SUCCESS } else { ExitCode::FAILURE });
    }
    if mode == "list" {
        list_sites(&root, &pattern)?;
        return Ok(ExitCode::SUCCESS);
    }
    Ok(if check(&root, &pattern)? > 0 { ExitCode::FAILURE } else { ExitCode::SUCCESS })
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("check-console-log: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_console_log_only() -> Result<(), regex::Error> {
        let pattern = Regex::new(r"\bconsole\.log\s*\(")?;
        assert_eq!(scan_text("console.log (a, b)", &pattern).len(), 1);
        assert!(scan_text("console.warn('x')", &pattern).is_empty());
        Ok(())
    }
}
