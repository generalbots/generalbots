//! Guard #2125: dangerous JWT decode and payload-only identity claims.

use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const SCAN_ROOT: &str = "botserver";
const ALLOWLIST: &str = "scripts/jwt_hardening_allowlist.txt";
const DANGEROUS: [&str; 2] = ["jsonwebtoken::dangerous", "insecure_decode"];
const PAYLOAD_DECODERS: [&str; 4] = ["URL_SAFE_NO_PAD", "base64url_decode(", "base64_url_decode(", "decode_jwt_payload("];
const IDENTITY_CLAIMS: [&str; 3] = ["get(\"sub\")", "get(\"user_id\")", "get(\"email\")"];
const SHARED_VERIFIER: [&str; 2] = ["verify_hs256_jwt", "verify_saas_jwt"];

fn is_test_file(relative: &Path) -> bool {
    let name = relative.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if name == "tests.rs" || name.ends_with("_tests.rs") {
        return true;
    }
    relative.components().any(|part| part.as_os_str() == "tests")
}

fn scan_text(relative: &Path, text: &str) -> Vec<String> {
    if is_test_file(relative) {
        return Vec::new();
    }
    let mut violations = Vec::new();
    for pattern in DANGEROUS {
        if text.contains(pattern) {
            violations.push(format!("dangerous-decode: uses `{pattern}`"));
        }
    }
    let decodes = PAYLOAD_DECODERS.iter().any(|marker| text.contains(marker));
    let reads = IDENTITY_CLAIMS.iter().any(|marker| text.contains(marker));
    let verifies = SHARED_VERIFIER.iter().any(|marker| text.contains(marker));
    if decodes && reads && !verifies {
        violations.push("payload-only-identity: decodes a JWT payload and reads identity claims without calling the shared verifier".to_string());
    }
    violations
}

fn walk(dir: &Path, root: &Path, files: &mut Vec<PathBuf>) -> Result<(), Box<dyn std::error::Error>> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            walk(&path, root, files)?;
        } else if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("rs") {
            if let Ok(relative) = path.strip_prefix(root) {
                files.push(relative.to_path_buf());
            }
        }
    }
    Ok(())
}

fn rust_files(root: &Path) -> Result<Vec<PathBuf>, Box<dyn std::error::Error>> {
    let mut files = Vec::new();
    walk(&root.join(SCAN_ROOT), root, &mut files)?;
    files.sort();
    Ok(files)
}

fn read_allowlist(root: &Path) -> Vec<(String, String)> {
    let path = root.join(ALLOWLIST);
    let Ok(text) = fs::read_to_string(path) else { return Vec::new() };
    let mut entries = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (target, reason) = match line.split_once('#') {
            Some((target, reason)) => (target.trim(), reason.trim()),
            None => (line, ""),
        };
        entries.push((target.to_string(), reason.to_string()));
    }
    entries
}

fn run_check(root: &Path) -> Result<usize, Box<dyn std::error::Error>> {
    let allowlist = read_allowlist(root);
    let allowed: HashSet<&str> = allowlist.iter().map(|(path, _)| path.as_str()).collect();
    let mut used: HashSet<String> = HashSet::new();
    let mut failures = 0usize;
    for relative in rust_files(root)? {
        let text = fs::read_to_string(root.join(&relative)).unwrap_or_default();
        let posix = relative.to_string_lossy().replace('\\', "/");
        for violation in scan_text(&relative, &text) {
            if violation.starts_with("payload-only-identity") && allowed.contains(posix.as_str()) {
                used.insert(posix.clone());
                continue;
            }
            eprintln!("{posix}: {violation}");
            failures += 1;
        }
    }
    for (path, _) in &allowlist {
        if !used.contains(path) {
            eprintln!("{ALLOWLIST}: stale entry (no violation anymore): {path}");
            failures += 1;
        }
    }
    if failures > 0 {
        eprintln!("\n{failures} JWT hardening violation(s). Route the file through botsecurity_core::verified_jwt or justify it in {ALLOWLIST}.");
    } else {
        println!("jwt-hardening: clean");
    }
    Ok(failures)
}

fn self_test() -> bool {
    let mut failures = 0;
    let dangerous = scan_text(Path::new("botserver/src/x.rs"), "let d = jsonwebtoken::dangerous::insecure_decode(t);");
    if !dangerous.iter().any(|v| v.starts_with("dangerous-decode")) {
        eprintln!("self-test: dangerous-decode did not fire");
        failures += 1;
    }
    let unverified = scan_text(Path::new("botserver/src/y.rs"), "let p = URL_SAFE_NO_PAD.decode(seg)?;\nlet sub = p.get(\"sub\");");
    if !unverified.iter().any(|v| v.starts_with("payload-only-identity")) {
        eprintln!("self-test: payload-only-identity did not fire");
        failures += 1;
    }
    let verified = scan_text(Path::new("botserver/src/z.rs"), "let c = verify_hs256_jwt(token, secret)?;\nlet sub = c.sub;");
    if !verified.is_empty() {
        eprintln!("self-test: shared verifier flagged: {verified:?}");
        failures += 1;
    }
    let test_file = scan_text(Path::new("botserver/src/z_tests.rs"), "assert!(!src.contains(\"jsonwebtoken::dangerous\"));\nlet s = p.get(\"sub\");");
    if !test_file.is_empty() {
        eprintln!("self-test: test file flagged: {test_file:?}");
        failures += 1;
    }
    if failures > 0 {
        false
    } else {
        println!("jwt-hardening self-test: ok");
        true
    }
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|arg| arg != "--check" && arg != "--self-test") {
        return Ok(ExitCode::from(2));
    }
    if args.iter().any(|arg| arg == "--self-test") {
        return Ok(if self_test() { ExitCode::SUCCESS } else { ExitCode::FAILURE });
    }
    Ok(if run_check(&root)? > 0 { ExitCode::FAILURE } else { ExitCode::SUCCESS })
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => { eprintln!("check-jwt-hardening: {error}"); ExitCode::FAILURE }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_payload_only_identity_and_ignores_tests() {
        let path = Path::new("botserver/src/y.rs");
        let found = scan_text(path, "let p = URL_SAFE_NO_PAD.decode(seg)?;\nlet sub = p.get(\"sub\");");
        assert_eq!(found.len(), 1);
        assert!(scan_text(Path::new("botserver/src/y_tests.rs"), "let sub = p.get(\"sub\");").is_empty());
    }
}
