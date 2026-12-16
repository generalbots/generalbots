use super::util::{
    has_distinct_over_two, normalize_long_equals, py_repr_str, repo_root, resolve_path,
    take_value, TempDir,
};
use regex::Regex;
use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const ROOT_TOKEN_PATTERN: &str = r"\bhvs\.[A-Za-z0-9_-]{20,}\b";
const VAULT_TOKEN_PATTERN: &str =
    r"(?im)^\s*VAULT_TOKEN\s*=\s*(hvs\.[A-Za-z0-9_-]{20,})\s*$";
const KEY_PATTERN: &str = r"(?i)\b([\w.-]*unseal[\w.-]*)\s*=\s*([A-Za-z0-9+=]{20,})";
const FIXTURE_WORDS: [&str; 6] = [
    "test",
    "example",
    "placeholder",
    "dummy",
    "sample",
    "super_secret",
];
const SCAN_SUFFIXES: [&str; 17] = [
    ".rs", ".py", ".sh", ".toml", ".json", ".yaml", ".yml", ".env", ".txt", ".md", ".csv",
    ".ini", ".conf", ".cfg", ".bas", ".sql", "",
];
const SKIP_DIRS: [&str; 6] = [".git", "target", "node_modules", "book", "dist", "work"];
const JWT_MODULE: &str = "botserver/crates/botsecurity-core/src/jwt_secret.rs";
const JWT_TESTS: &str = "botserver/crates/botsecurity-core/src/jwt_secret_tests.rs";
const VERIFY_MODULE: &str = "botserver/crates/botsecurity-core/src/verified_jwt.rs";
const JWT_REQUIRED: [&str; 3] = [
    "pub const CONFIG_FILE: &str = \"conf/system/directory_config.json\";",
    "crate::jwt_secret_store::write_secret_at(&config_file_path(), CONFIG_KEY, secret)",
    "JwtSecretError::NotPersisted",
];
const JWT_REQUIRED_TESTS: [&str; 2] = [
    "fn a_fresh_stack_without_conf_system_keeps_one_secret_across_boots",
    "fn an_existing_persisted_secret_is_kept_on_a_fresh_boot",
];
const VERIFY_FORBIDDEN: [&str; 7] = [
    "reqwest::",
    "VaultClient",
    "vaultrs::",
    "sql_query(",
    "diesel::",
    "get_directory_config",
    "zitadel",
];

struct Finding {
    rule: &'static str,
    detail: String,
}

impl Finding {
    fn text(&self) -> String {
        format!("{}: {}", self.rule, self.detail)
    }
}

fn within_repo(path: &Path, repo: Option<&Path>, root: &Path) -> bool {
    let resolved = match resolve_path(path) {
        Ok(path) => path,
        Err(_) => return true,
    };
    let repo_path: PathBuf = match repo {
        Some(repo) => repo.to_path_buf(),
        None => {
            let output = Command::new("git")
                .arg("-C")
                .arg(root)
                .args(["rev-parse", "--show-toplevel"])
                .stderr(Stdio::null())
                .output();
            match output {
                Ok(output) if output.status.success() => {
                    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
                    if text.is_empty() {
                        root.to_path_buf()
                    } else {
                        PathBuf::from(text)
                    }
                }
                _ => root.to_path_buf(),
            }
        }
    };
    let repo_resolved = match resolve_path(&repo_path) {
        Ok(path) => path,
        Err(_) => return true,
    };
    if resolved == repo_resolved {
        return true;
    }
    resolved
        .ancestors()
        .skip(1)
        .any(|parent| parent == repo_resolved.as_path())
}

fn expand_tilde(raw: &str) -> PathBuf {
    if raw == "~" {
        if let Ok(home) = env::var("HOME") {
            return PathBuf::from(home);
        }
    } else if let Some(rest) = raw.strip_prefix("~/") {
        if let Ok(home) = env::var("HOME") {
            return Path::new(&home).join(rest);
        }
    }
    PathBuf::from(raw)
}

fn check_key_path(raw: &str, repo: Option<&Path>, root: &Path) -> Vec<Finding> {
    let mut findings: Vec<Finding> = Vec::new();
    let path = expand_tilde(raw);
    if within_repo(&path, repo, root) {
        findings.push(Finding {
            rule: "key-outside-repo",
            detail: format!(
                "{} resolves inside the repository; keep the unseal key in a runtime location (for example the private credential store or a file under the OS temp directory)",
                path.display()
            ),
        });
        return findings;
    }
    if !path.exists() {
        findings.push(Finding {
            rule: "key-outside-repo",
            detail: format!("{} does not exist", path.display()),
        });
        return findings;
    }
    if !path.is_file() {
        findings.push(Finding {
            rule: "key-outside-repo",
            detail: format!("{} is not a regular file", path.display()),
        });
        return findings;
    }
    let metadata = match fs::metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) => {
            findings.push(Finding {
                rule: "key-outside-repo",
                detail: format!("{}: {}", path.display(), error),
            });
            return findings;
        }
    };
    if metadata.len() == 0 {
        findings.push(Finding {
            rule: "key-outside-repo",
            detail: format!("{} is empty", path.display()),
        });
        return findings;
    }
    let mode = metadata.permissions().mode() & 0o7777;
    if mode & 0o077 != 0 {
        findings.push(Finding {
            rule: "key-outside-repo",
            detail: format!(
                "{} is readable by group/other (mode {:04o}); chmod 600 it",
                path.display(),
                mode
            ),
        });
    }
    findings
}

fn looks_like_placeholder(value: &str) -> bool {
    if !has_distinct_over_two(value) {
        return true;
    }
    let lowered = value.to_lowercase();
    FIXTURE_WORDS.iter().any(|word| lowered.contains(*word))
}

fn suffix_lower(path: &Path) -> String {
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    match name.rfind('.') {
        Some(0) | None => String::new(),
        Some(pos) => name[pos..].to_lowercase(),
    }
}

fn scan_repository(root: &Path) -> Vec<Finding> {
    let mut findings: Vec<Finding> = Vec::new();
    let output = match Command::new("git")
        .arg("-C")
        .arg(root)
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])
        .output()
    {
        Ok(output) => output,
        Err(error) => {
            return vec![Finding {
                rule: "key-outside-repo",
                detail: format!("git is required to list files: {}", error),
            }]
        }
    };
    if !output.status.success() {
        return vec![Finding {
            rule: "key-outside-repo",
            detail: "git could not list the tree".to_string(),
        }];
    }
    let key_regex = match Regex::new(KEY_PATTERN) {
        Ok(re) => re,
        Err(_) => return findings,
    };
    let root_regex = match Regex::new(ROOT_TOKEN_PATTERN) {
        Ok(re) => re,
        Err(_) => return findings,
    };
    let vault_regex = match Regex::new(VAULT_TOKEN_PATTERN) {
        Ok(re) => re,
        Err(_) => return findings,
    };
    for raw in output.stdout.split(|b| *b == 0) {
        if raw.is_empty() {
            continue;
        }
        let relative = String::from_utf8_lossy(raw).to_string();
        let path = root.join(&relative);
        if relative
            .split('/')
            .any(|part| SKIP_DIRS.contains(&part))
        {
            continue;
        }
        let suffix = suffix_lower(Path::new(&relative));
        if !SCAN_SUFFIXES.contains(&suffix.as_str()) {
            continue;
        }
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(_) => continue,
        };
        let text = String::from_utf8_lossy(&bytes);
        for (index, line) in text.lines().enumerate() {
            let captures = match key_regex.captures(line) {
                Some(captures) => captures,
                None => continue,
            };
            let name = captures.get(1).map(|m| m.as_str()).unwrap_or("");
            let value = captures.get(2).map(|m| m.as_str()).unwrap_or("");
            if name.to_lowercase().contains("file")
                || name.to_lowercase().contains("path")
                || name.to_lowercase().contains("dir")
            {
                continue;
            }
            if !looks_like_placeholder(value) {
                findings.push(Finding {
                    rule: "key-outside-repo",
                    detail: format!(
                        "{}:{} carries a live unseal-key assignment",
                        relative,
                        index + 1
                    ),
                });
                break;
            }
        }
        if [".md", ".example", ".tmpl", ".sample"].contains(&suffix.as_str()) {
            continue;
        }
        for (index, line) in text.lines().enumerate() {
            let found = match root_regex.find(line) {
                Some(m) => Some(m.as_str()),
                None => vault_regex.find(line).map(|m| m.as_str()),
            };
            if let Some(matched) = found {
                if looks_like_placeholder(matched) {
                    continue;
                }
                findings.push(Finding {
                    rule: "key-outside-repo",
                    detail: format!(
                        "{}:{} carries what looks like a live Vault token",
                        relative,
                        index + 1
                    ),
                });
                break;
            }
        }
    }
    findings
}

fn check_jwt_continuity(root: &Path) -> Vec<Finding> {
    let mut findings: Vec<Finding> = Vec::new();
    for relative in [JWT_MODULE, JWT_TESTS, VERIFY_MODULE] {
        if !root.join(relative).is_file() {
            findings.push(Finding {
                rule: "jwt-continuity",
                detail: format!("{} is missing", relative),
            });
        }
    }
    if !findings.is_empty() {
        return findings;
    }
    let module = fs::read_to_string(root.join(JWT_MODULE)).unwrap_or_default();
    for needle in JWT_REQUIRED {
        if !module.contains(needle) {
            findings.push(Finding {
                rule: "jwt-continuity",
                detail: format!(
                    "{} no longer persists the secret ({} not found)",
                    JWT_MODULE,
                    py_repr_str(needle)
                ),
            });
        }
    }
    let tests = fs::read_to_string(root.join(JWT_TESTS)).unwrap_or_default();
    for needle in JWT_REQUIRED_TESTS {
        if !tests.contains(needle) {
            findings.push(Finding {
                rule: "jwt-continuity",
                detail: format!(
                    "{} lost the restart regression {}",
                    JWT_TESTS,
                    py_repr_str(needle)
                ),
            });
        }
    }
    let verifier = fs::read_to_string(root.join(VERIFY_MODULE)).unwrap_or_default();
    for needle in VERIFY_FORBIDDEN {
        if verifier.contains(needle) {
            findings.push(Finding {
                rule: "jwt-continuity",
                detail: format!(
                    "{} reached {}: token verification must not depend on the directory or the database",
                    VERIFY_MODULE,
                    py_repr_str(needle)
                ),
            });
        }
    }
    findings
}

fn run_check(root: &Path) -> i32 {
    let mut findings = scan_repository(root);
    findings.extend(check_jwt_continuity(root));
    let key_file = match env::var("VAULT_UNSEAL_KEY_FILE") {
        Ok(value) if !value.is_empty() => Some(value),
        _ => match env::var("GB_VAULT_UNSEAL_KEY_FILE") {
            Ok(value) if !value.is_empty() => Some(value),
            _ => None,
        },
    };
    if let Some(key_file) = key_file {
        findings.extend(check_key_path(&key_file, None, root));
    }
    if !findings.is_empty() {
        for finding in &findings {
            eprintln!("identity-secrets: {}", finding.text());
        }
        return 1;
    }
    println!("identity-secrets: ok (no key material in the tree; JWT secret is durable)");
    0
}

fn expect_finding(
    rule: &str,
    planted: &str,
    path: &Path,
    findings: &[Finding],
    should_fire: bool,
    failures: &mut Vec<String>,
) {
    let fired = findings.iter().any(|f| f.rule == rule);
    if fired != should_fire {
        let verb = if should_fire { "did not fire" } else { "fired" };
        failures.push(format!(
            "{} {} for {}: {}",
            rule,
            verb,
            path.display(),
            planted
        ));
    }
}

fn self_test(root: &Path) -> i32 {
    let mut failures: Vec<String> = Vec::new();
    let fixture_key = ["Zm9v", "YmFy", "YmF6", "cXV4", "cXV1eA=="].join("");
    let fixture_line = format!("Vault_Unseal_Key_1={}", fixture_key);
    let tmp = match TempDir::new("gb-identity-") {
        Ok(tmp) => tmp,
        Err(error) => {
            eprintln!("identity-secrets self-test: {}", error);
            return 1;
        }
    };
    let scratch = tmp.path();
    let checkout = scratch.join("checkout");
    let inside = checkout.join("unseal-keys");
    let _ = fs::create_dir_all(&checkout);
    let _ = fs::write(&inside, format!("{}\n", fixture_line));
    let _ = fs::set_permissions(&inside, fs::Permissions::from_mode(0o600));
    let found = check_key_path(
        &inside.display().to_string(),
        Some(checkout.as_path()),
        root,
    );
    expect_finding(
        "key-outside-repo",
        "key inside the checkout",
        &inside,
        &found,
        true,
        &mut failures,
    );
    let outside = scratch.join("runtime/unseal-keys");
    if let Some(parent) = outside.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(&outside, format!("{}\n", fixture_line));
    let _ = fs::set_permissions(&outside, fs::Permissions::from_mode(0o644));
    let found = check_key_path(
        &outside.display().to_string(),
        Some(checkout.as_path()),
        root,
    );
    expect_finding(
        "key-outside-repo",
        "world-readable key outside",
        &outside,
        &found,
        true,
        &mut failures,
    );
    let _ = fs::set_permissions(&outside, fs::Permissions::from_mode(0o600));
    let found = check_key_path(
        &outside.display().to_string(),
        Some(checkout.as_path()),
        root,
    );
    expect_finding(
        "key-outside-repo",
        "0600 key outside",
        &outside,
        &found,
        false,
        &mut failures,
    );
    let missing = scratch.join("runtime/absent");
    let found = check_key_path(
        &missing.display().to_string(),
        Some(checkout.as_path()),
        root,
    );
    expect_finding(
        "key-outside-repo",
        "missing key file",
        &missing,
        &found,
        true,
        &mut failures,
    );
    let key_regex = match Regex::new(KEY_PATTERN) {
        Ok(re) => re,
        Err(_) => return 1,
    };
    let planted = key_regex.captures(&fixture_line);
    match planted {
        Some(captures) => {
            let value = captures.get(2).map(|m| m.as_str()).unwrap_or("");
            if looks_like_placeholder(value) {
                failures.push("key-outside-repo does not match a real assignment".to_string());
            }
        }
        None => failures.push("key-outside-repo does not match a real assignment".to_string()),
    }
    if key_regex
        .find("Vault_Unseal_Key_N=<base64>")
        .is_some()
    {
        failures.push(
            "key-outside-repo must not fire on the documented placeholder".to_string(),
        );
    }
    let repeated_line = format!("VAULT_UNSEAL_KEY_1={}", "x".repeat(40));
    match key_regex.captures(&repeated_line) {
        Some(captures) => {
            let value = captures.get(2).map(|m| m.as_str()).unwrap_or("");
            if !looks_like_placeholder(value) {
                failures.push(
                    "key-outside-repo must treat a repeated value as a placeholder".to_string(),
                );
            }
        }
        None => failures.push(
            "key-outside-repo must treat a repeated value as a placeholder".to_string(),
        ),
    }
    if key_regex
        .find("VAULT_UNSEAL_KEYS_FILE=/opt/gbo/secrets/vault-unseal-keys")
        .is_some()
    {
        failures.push("key-outside-repo must not read a path as a key".to_string());
    }
    if let Ok(root_regex) = Regex::new(ROOT_TOKEN_PATTERN) {
        let token_line = format!("TOKEN=\"{}CAESIJabc123def456ghi789\"", "hvs.");
        if root_regex.find(&token_line).is_none() {
            failures.push("key-outside-repo does not match a root token".to_string());
        }
    }
    let jwt = check_jwt_continuity(root);
    if jwt.iter().any(|f| f.rule == "jwt-continuity") {
        let text = jwt
            .iter()
            .map(|f| f.text())
            .collect::<Vec<_>>()
            .join("; ");
        failures.push(format!("jwt-continuity fires on the current tree: {}", text));
    }
    if !failures.is_empty() {
        for failure in &failures {
            eprintln!("identity-secrets self-test: {}", failure);
        }
        return 1;
    }
    println!("identity-secrets self-test: ok (every rule fails closed)");
    0
}

pub fn check_identity_secrets_main(raw_args: Vec<String>) -> i32 {
    let args = normalize_long_equals(raw_args);
    let mut key_file: Option<String> = None;
    let mut self_test_flag = false;
    let mut i = 0usize;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--check" => {}
            "--self-test" => self_test_flag = true,
            "--key-file" => match take_value(&args, &mut i, arg) {
                Ok(v) => key_file = Some(v),
                Err(msg) => {
                    eprintln!("check-identity-secrets.py: error: {}", msg);
                    return 2;
                }
            },
            _ => {
                eprintln!(
                    "check-identity-secrets.py: error: unrecognized arguments: {}",
                    arg
                );
                return 2;
            }
        }
        i += 1;
    }
    let root = repo_root();
    if self_test_flag {
        return self_test(&root);
    }
    if let Some(path) = key_file {
        let findings = check_key_path(&path, None, &root);
        if !findings.is_empty() {
            for finding in &findings {
                eprintln!("identity-secrets: {}", finding.text());
            }
            return 1;
        }
        return 0;
    }
    run_check(&root)
}
