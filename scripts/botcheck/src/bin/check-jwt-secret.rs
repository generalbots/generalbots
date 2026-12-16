//! Guard #2140: single SaaS JWT secret resolver.

use regex::Regex;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const SCAN_DIRS: [&str; 3] = ["botserver", "bottest", "botlib"];
const CANONICAL: &str = "botserver/crates/botsecurity-core/src/jwt_secret.rs";
const PLACEHOLDERS: [&str; 2] = ["dev-secret-key-change-in-production", "change-me-in-production"];
const ENV_READS: [&str; 2] = ["var(\"SAAS_JWT_SECRET\")", "var(\"JWT_SECRET\")"];
const CONFIG_KEY_READ: &str = "get(\"saas_jwt_secret\")";
const POLICY_OVERRIDE: [&str; 3] = ["jwt_secret::resolve_secret(", "jwt_secret::resolve_with(", "JwtSecretPolicy"];
const SHARED_RESOLVER: [&str; 2] = ["verified_jwt::resolve_saas_jwt_secret", "verified_jwt::verify_saas_jwt"];
const ENV_ALLOWLIST: [&str; 1] = ["botserver/crates/botsecurity-crypto/src/encryption/master_key_lock.rs"];
const CONSUMERS: [(&str, &str); 3] = [
    ("botserver/src", "botserver routes"),
    ("botserver/crates/botsettings", "settings/2FA API"),
    ("botserver/crates/botvibe", "Vibe domain auth"),
];

fn is_test_file(relative: &Path) -> bool {
    let name = relative.file_name().and_then(|n| n.to_str()).unwrap_or("");
    name == "tests.rs" || name.ends_with("_tests.rs") || relative.components().any(|part| part.as_os_str() == "tests")
}

fn scan_text(relative: &Path, text: &str, resolver: &Regex, wrapper: &Regex) -> Vec<String> {
    let posix = relative.to_string_lossy().replace('\\', "/");
    let canonical = posix == CANONICAL;
    let test_file = is_test_file(relative);
    let mut violations = Vec::new();
    if resolver.is_match(text) && !canonical {
        violations.push(format!("single-resolver: defines resolve_saas_jwt_secret; call {CANONICAL} instead"));
    }
    if !canonical && !test_file && wrapper.is_match(text) {
        violations.push("no-wrapper-resolver: defines a local *saas_jwt_secret helper instead of calling botsecurity_core::verified_jwt".to_string());
    }
    if !canonical && !test_file && posix.ends_with(".rs") {
        for literal in PLACEHOLDERS {
            if text.contains(literal) {
                violations.push(format!("no-hardcoded-default: contains the placeholder literal `{literal}`"));
            }
        }
    }
    if !canonical && !test_file && !ENV_ALLOWLIST.contains(&posix.as_str()) {
        for pattern in ENV_READS {
            if text.contains(pattern) {
                violations.push(format!("no-second-env-read: reads {pattern} directly; the only reader is {CANONICAL}"));
            }
        }
    }
    if !canonical && !test_file && text.contains(CONFIG_KEY_READ) {
        violations.push(format!("single-resolver: reads the saas_jwt_secret config key directly; the only reader is {CANONICAL}"));
    }
    if !canonical && !test_file {
        for pattern in POLICY_OVERRIDE {
            if text.contains(pattern) {
                violations.push(format!("no-policy-override: uses `{pattern}` outside the canonical module; the build policy must come from JwtSecretPolicy::from_env"));
            }
        }
    }
    violations
}

fn consumer_violations(base: &Path, files: &[PathBuf]) -> Vec<String> {
    let mut violations = Vec::new();
    for (prefix, label) in CONSUMERS {
        let owned: Vec<&PathBuf> = files.iter().filter(|path| path.to_string_lossy().replace('\\', "/").starts_with(prefix)).collect();
        if owned.is_empty() {
            continue;
        }
        let shared = owned.iter().any(|path| {
            let text = fs::read_to_string(base.join(path)).unwrap_or_default();
            SHARED_RESOLVER.iter().any(|marker| text.contains(marker))
        });
        if !shared {
            violations.push(format!("consumers-share-it: {label} ({prefix}) does not call botsecurity_core::verified_jwt::{{resolve_saas_jwt_secret, verify_saas_jwt}}"));
        }
    }
    violations
}

fn walk(base: &Path, dir: &Path, files: &mut Vec<PathBuf>) -> Result<(), Box<dyn std::error::Error>> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            walk(base, &path, files)?;
        } else if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("rs") {
            if let Ok(relative) = path.strip_prefix(base) {
                files.push(relative.to_path_buf());
            }
        }
    }
    Ok(())
}

fn rust_files(base: &Path) -> Result<Vec<PathBuf>, Box<dyn std::error::Error>> {
    let mut files = Vec::new();
    for directory in SCAN_DIRS {
        walk(base, &base.join(directory), &mut files)?;
    }
    files.sort();
    Ok(files)
}

fn run_check(base: &Path, resolver: &Regex, wrapper: &Regex) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let files = rust_files(base)?;
    if files.is_empty() {
        eprintln!("jwt-secret: no Rust sources under {}; nothing to check", base.display());
        return Ok(ExitCode::from(2));
    }
    let mut failures = 0usize;
    for relative in &files {
        let text = fs::read_to_string(base.join(relative)).unwrap_or_default();
        let posix = relative.to_string_lossy().replace('\\', "/");
        for violation in scan_text(relative, &text, resolver, wrapper) {
            eprintln!("{posix}: {violation}");
            failures += 1;
        }
    }
    for violation in consumer_violations(base, &files) {
        eprintln!("{violation}");
        failures += 1;
    }
    if failures > 0 {
        eprintln!("\n{failures} SaaS JWT secret violation(s). The only resolver is {CANONICAL}.");
        Ok(ExitCode::FAILURE)
    } else {
        println!("jwt-secret: clean");
        Ok(ExitCode::SUCCESS)
    }
}

fn self_test(resolver: &Regex, wrapper: &Regex) -> bool {
    let mut failures = 0usize;
    let mut expect = |rule: &str, path: &str, text: &str, should_fire: bool| {
        let fired = scan_text(Path::new(path), text, resolver, wrapper).iter().any(|violation| violation.starts_with(rule));
        if fired != should_fire {
            let verb = if should_fire { "did not fire" } else { "fired" };
            eprintln!("self-test: {rule} {verb} on {path}");
            failures += 1;
        }
    };
    expect("single-resolver", "botserver/crates/botvibe/src/x.rs", "pub fn resolve_saas_jwt_secret() -> String { 1 }", true);
    expect("no-wrapper-resolver", "botserver/crates/botvibe/src/x.rs", "pub fn saas_jwt_secret() -> String { String::new() }", true);
    expect("no-hardcoded-default", "botserver/src/x.rs", "let s = \"dev-secret-key-change-in-production-minimum-32-chars\";", true);
    expect("no-second-env-read", "botserver/src/x.rs", "let s = std::env::var(\"SAAS_JWT_SECRET\");", true);
    expect("single-resolver", "botserver/src/x.rs", "json.get(\"saas_jwt_secret\")", true);
    expect("no-policy-override", "botserver/src/x.rs", "let s = jwt_secret::resolve_with(inputs, policy, persist);", true);
    let canonical = "pub const DEV_FALLBACK_SECRET: &str = \"dev-secret-key-change-in-production-minimum-32-chars\";\npub fn resolve_saas_jwt_secret() -> Result<String, JwtSecretError> { let _ = std::env::var(\"JWT_SECRET\"); Ok(String::new()) }\n";
    expect("single-resolver", CANONICAL, canonical, false);
    expect("no-hardcoded-default", CANONICAL, canonical, false);
    expect("no-policy-override", CANONICAL, "let s = resolve_with(i, p, f);", false);
    let test_file = "let s = std::env::var(\"JWT_SECRET\"); // dev-secret-key-change-in-production";
    expect("no-hardcoded-default", "botserver/crates/x/src/y_tests.rs", test_file, false);
    expect("no-second-env-read", "botserver/crates/x/src/y_tests.rs", test_file, false);
    let allowlisted = "if let Ok(jwt) = std::env::var(\"JWT_SECRET\") { }";
    expect("no-second-env-read", "botserver/crates/botsecurity-crypto/src/encryption/master_key_lock.rs", allowlisted, false);
    if failures > 0 {
        false
    } else {
        println!("jwt-secret self-test: ok (every rule fails closed)");
        true
    }
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let resolver = Regex::new(r"\bfn\s+resolve_saas_jwt_secret\b")?;
    let wrapper = Regex::new(r"\bfn\s+\w*saas_jwt_secret\s*\(")?;
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|arg| arg != "--check" && arg != "--self-test") {
        return Ok(ExitCode::from(2));
    }
    if args.iter().any(|arg| arg == "--self-test") {
        return Ok(if self_test(&resolver, &wrapper) { ExitCode::SUCCESS } else { ExitCode::FAILURE });
    }
    let base = match env::var("GB_JWT_SECRET_ROOT") {
        Ok(value) => PathBuf::from(value),
        Err(_) => Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."),
    };
    run_check(&base, &resolver, &wrapper)
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => { eprintln!("check-jwt-secret: {error}"); ExitCode::FAILURE }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_wrapper_and_allows_canonical() -> Result<(), regex::Error> {
        let resolver = Regex::new(r"\bfn\s+resolve_saas_jwt_secret\b")?;
        let wrapper = Regex::new(r"\bfn\s+\w*saas_jwt_secret\s*\(")?;
        let found = scan_text(Path::new("botserver/crates/botvibe/src/x.rs"), "pub fn saas_jwt_secret() -> String { String::new() }", &resolver, &wrapper);
        assert_eq!(found.len(), 1);
        assert!(scan_text(Path::new(CANONICAL), "pub fn resolve_saas_jwt_secret() {}", &resolver, &wrapper).is_empty());
        Ok(())
    }
}
