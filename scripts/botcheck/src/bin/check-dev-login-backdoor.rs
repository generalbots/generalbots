//! Guard #2759: no static admin login backdoor in production Rust sources.

use regex::Regex;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const SCAN_ROOT: &str = "botserver";
const LOGIN_HELPER: &str = "login_helpers.rs";
const EMAIL_MARKER: &str = "admin@localhost";
const MARKERS: [&str; 3] = [
    "BOTSERVER_DEV_MODE",
    "password == \"dev\"",
    "password.eq_ignore_ascii_case(\"dev\")",
];

fn is_test_path(relative: &Path) -> bool {
    let name = relative.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let parts: Vec<&str> = relative.components().map(|c| c.as_os_str().to_str().unwrap_or("")).collect();
    if parts.len() > 1 {
        for part in &parts[..parts.len() - 1] {
            if matches!(*part, "tests" | "test" | "testdata" | "benches" | "target") {
                return true;
            }
        }
    }
    name == "tests.rs" || name.ends_with("_test.rs") || name.ends_with("_tests.rs")
}

fn strip_cfg_test(text: &str, pattern: &Regex) -> String {
    let mut out = String::new();
    let mut pos = 0usize;
    for matched in pattern.find_iter(text) {
        let start = matched.start();
        if start < pos {
            continue;
        }
        let end_pos = matched.end();
        let brace = text[end_pos..].find('{').map(|offset| end_pos + offset);
        let semicolon = text[end_pos..].find(';').map(|offset| end_pos + offset);
        let end = match (brace, semicolon) {
            (None, Some(semi)) => semi + 1,
            (None, None) => end_pos,
            (Some(brace_pos), Some(semi)) if semi < brace_pos => semi + 1,
            (Some(brace_pos), _) => {
                let mut depth = 0i32;
                let mut finish = text.len();
                for (index, byte) in text.bytes().enumerate().skip(brace_pos) {
                    if byte == b'{' {
                        depth += 1;
                    } else if byte == b'}' {
                        depth -= 1;
                        if depth == 0 {
                            finish = index + 1;
                            break;
                        }
                    }
                }
                finish
            }
        };
        out.push_str(&text[pos..start]);
        let newlines = text[start..end.min(text.len())].bytes().filter(|&b| b == b'\n').count();
        for _ in 0..newlines {
            out.push('\n');
        }
        pos = end.min(text.len());
    }
    out.push_str(&text[pos..]);
    out
}

fn scan_text(text: &str, source: &str, pattern: &Regex) -> Vec<String> {
    let mut violations = Vec::new();
    let cleaned = strip_cfg_test(text, pattern);
    let extra_email = source.ends_with(LOGIN_HELPER);
    for (index, line) in cleaned.lines().enumerate() {
        let number = index + 1;
        for marker in MARKERS {
            if line.contains(marker) {
                violations.push(format!("{source}:{number}: dev-login backdoor marker `{marker}`"));
            }
        }
        if extra_email && line.contains(EMAIL_MARKER) {
            violations.push(format!("{source}:{number}: dev-login backdoor marker `{EMAIL_MARKER}`"));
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
        if path.is_dir() {
            walk(root, &path, files)?;
        } else if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("rs") {
            if let Ok(relative) = path.strip_prefix(root) {
                if !is_test_path(relative) {
                    files.push(relative.to_path_buf());
                }
            }
        }
    }
    Ok(())
}

fn rust_files(root: &Path) -> Result<Vec<PathBuf>, Box<dyn std::error::Error>> {
    let mut files = Vec::new();
    walk(root, &root.join(SCAN_ROOT), &mut files)?;
    files.sort();
    Ok(files)
}

fn run_check(root: &Path, pattern: &Regex) -> Result<usize, Box<dyn std::error::Error>> {
    let mut failures = 0usize;
    for relative in rust_files(root)? {
        let text = fs::read_to_string(root.join(&relative)).unwrap_or_default();
        let source = relative.to_string_lossy().replace('\\', "/");
        for violation in scan_text(&text, &source, pattern) {
            eprintln!("{violation}");
            failures += 1;
        }
    }
    if failures > 0 {
        eprintln!("\n{failures} dev-login backdoor marker(s); no build may accept a hardcoded admin credential (#2759).");
    } else {
        println!("dev-login-backdoor: clean");
    }
    Ok(failures)
}

fn self_test(pattern: &Regex) -> bool {
    let mut failures = 0;
    let planted = "if std::env::var(\"BOTSERVER_DEV_MODE\").is_ok()\n    && email.eq_ignore_ascii_case(\"admin@localhost\")\n    && password == \"dev\"\n{\n    return Some(\"1\".to_string());\n}\n";
    let source = "botserver/crates/botcloud/src/api/login_helpers.rs";
    if scan_text(planted, source, pattern).is_empty() {
        eprintln!("self-test: the legacy backdoor was not detected");
        failures += 1;
    }
    let clean = "if !credentials_authorize(&json, email, password) { continue; }\n";
    if !scan_text(clean, source, pattern).is_empty() {
        eprintln!("self-test: the fixed predicate was flagged");
        failures += 1;
    }
    let with_test = format!("{clean}#[cfg(test)]\nmod tests {{\n    assert!(!credentials_authorize(&json, \"admin@localhost\", \"dev\"));\n}}\n");
    if !scan_text(&with_test, source, pattern).is_empty() {
        eprintln!("self-test: test-module legacy strings were flagged");
        failures += 1;
    }
    if failures > 0 {
        false
    } else {
        println!("dev-login-backdoor self-test: ok");
        true
    }
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let pattern = Regex::new(r"#\[cfg\(\s*test\s*\)\]")?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let args: Vec<String> = env::args().skip(1).collect();
    let selftest = args.iter().any(|arg| arg == "--self-test");
    if args.iter().any(|arg| arg != "--check" && arg != "--self-test") {
        return Ok(ExitCode::from(2));
    }
    if selftest {
        return Ok(if self_test(&pattern) { ExitCode::SUCCESS } else { ExitCode::FAILURE });
    }
    Ok(if run_check(&root, &pattern)? > 0 { ExitCode::FAILURE } else { ExitCode::SUCCESS })
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => { eprintln!("check-dev-login-backdoor: {error}"); ExitCode::FAILURE }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_cfg_test_and_flags_login_helper() -> Result<(), regex::Error> {
        let pattern = Regex::new(r"#\[cfg\(\s*test\s*\)\]")?;
        let text = "fn ok() {}\n#[cfg(test)]\nmod tests { fn inner() { let _ = \"admin@localhost\"; } }\n";
        let source = "botserver/crates/botcloud/src/api/login_helpers.rs";
        assert!(scan_text(text, source, &pattern).is_empty());
        assert_eq!(scan_text("let _ = \"admin@localhost\";", source, &pattern).len(), 1);
        Ok(())
    }
}
