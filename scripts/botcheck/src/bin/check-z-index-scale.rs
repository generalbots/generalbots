//! Guard #2321: suite-wide z-index layers must use the --z-* scale tokens.

use regex::Regex;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const ROOT: &str = "botui/ui/suite";

fn scan_text(text: &str, pattern: &Regex) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    for caps in pattern.captures_iter(text) {
        let Some(matched) = caps.get(0) else { continue };
        let Some(value) = caps.get(1).and_then(|g| g.as_str().parse::<i64>().ok()) else { continue };
        if (0..=99).contains(&value) {
            continue;
        }
        let line = text[..matched.start()].bytes().filter(|&b| b == b'\n').count() + 1;
        let mut start = matched.start().saturating_sub(40);
        while !text.is_char_boundary(start) && start > 0 {
            start -= 1;
        }
        let mut end = (matched.end() + 20).min(text.len());
        while !text.is_char_boundary(end) && end > 0 {
            end -= 1;
        }
        let snippet: String = text[start..end].split_whitespace().collect::<Vec<_>>().join(" ").chars().take(160).collect();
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
            let lower = path.to_string_lossy().to_lowercase();
            if !(lower.ends_with(".css") || lower.ends_with(".js") || lower.ends_with(".html")) {
                continue;
            }
            if lower.ends_with(".orig") || lower.ends_with(".min.js") || lower.ends_with(".min.css") {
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
        let Ok(text) = fs::read_to_string(&path) else {
            eprintln!("warning: cannot read {}", path.display());
            continue;
        };
        let relative = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
        for (line, snippet) in scan_text(&text, pattern) {
            println!("{relative}:{line}: literal z-index outside the scale");
            println!("    {snippet}");
            violations += 1;
        }
    }
    if violations > 0 {
        println!("\n{violations} literal z-index value(s) — use a --z-* token");
    } else {
        println!("no literal z-index values outside the scale");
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
        ".modal { z-index: var(--z-modal); }",
        ".card { z-index: 2; }",
        ".label { z-index: 1 !important; }",
        ".below { z-index: 0; }",
        ".auto { z-index: auto; }",
        "el.style.zIndex = '5';",
        "    --z-modal: 1300;",
    ];
    let bad = [
        ".modal { z-index: 1300; }",
        ".toast { z-index: 9999 !important; }",
        ".splash { z-index: 2147483000; }",
        ".under { z-index: -10; }",
        "el.style.zIndex = '100000';",
        "'position:fixed;z-index:10050;'",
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
    if failures > 0 { false } else { println!("self-test ok"); true }
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let pattern = Regex::new(r#"(?i)(?:z-index\s*:\s*|zIndex\s*=\s*['"]?)(-?\d+)\b"#)?;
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
        eprintln!("Usage: check-z-index-scale [--check] [--list] [--self-test] [--root PATH]");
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
        Err(error) => { eprintln!("check-z-index-scale: {error}"); ExitCode::FAILURE }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_global_layers_only() -> Result<(), regex::Error> {
        let pattern = Regex::new(r#"(?i)(?:z-index\s*:\s*|zIndex\s*=\s*['"]?)(-?\d+)\b"#)?;
        assert_eq!(scan_text(".modal { z-index: 1300; }", &pattern).len(), 1);
        assert!(scan_text(".card { z-index: 2; }", &pattern).is_empty());
        Ok(())
    }
}
