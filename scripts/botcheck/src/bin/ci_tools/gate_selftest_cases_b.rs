use super::selftest_core::{env_map, gate, root_dir, shell_gate, strings, write_file, Case, CLEAN, VIOLATION};
use super::super::util::{copy_dir_all, run_capture};
use serde_json::Value;
use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn product_fixture(tmp: &Path) -> Result<PathBuf, String> {
    let root = tmp.join("product");
    let server = root.join("botserver");
    fs::create_dir_all(&server).map_err(|error| error.to_string())?;
    let source_server = root_dir().join("botserver");
    fs::copy(
        source_server.join("Cargo.toml"),
        server.join("Cargo.toml"),
    )
    .map_err(|error| error.to_string())?;
    if let Ok(entries) = fs::read_dir(&source_server) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with(".product") {
                fs::copy(entry.path(), server.join(&name))
                    .map_err(|error| error.to_string())?;
            }
        }
    }
    copy_dir_all(
        &source_server.join("src").join("apps").join("registry"),
        &server.join("src").join("apps").join("registry"),
    )
    .map_err(|error| error.to_string())?;
    Ok(root)
}

pub(super) fn product_profile(tmp: &Path) -> Result<Case, String> {
    let mut case = Case::new("product-profile");
    let root = product_fixture(tmp)?;
    let env = env_map(&[(
        "GB_PRODUCT_ROOT",
        root.to_string_lossy().into_owned(),
    )]);
    let actual = gate("product_profile_check.py", &[], None, &env);
    case.check("consistent", CLEAN, actual);
    let registry = root
        .join("botserver")
        .join("src")
        .join("apps")
        .join("registry")
        .join("entries.rs");
    let text = fs::read_to_string(&registry).map_err(|error| error.to_string())?;
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let dropped = lines.iter().position(|line| line.contains("id: \""));
    let Some(dropped) = dropped else {
        case.failures
            .push("fixture has no registry id to drop".to_string());
        return Ok(case);
    };
    let mut rebuilt = String::new();
    for (index, line) in lines.iter().enumerate() {
        if index != dropped {
            rebuilt.push_str(line);
        }
    }
    write_file(&registry, &rebuilt)?;
    let actual = gate("product_profile_check.py", &[], None, &env);
    case.check("id removed", VIOLATION, actual);
    Ok(case)
}

pub(super) fn app_budget(tmp: &Path) -> Result<Case, String> {
    let mut case = Case::new("app-complexity-budget");
    let budget = tmp.join("budget.toml");
    let budget_text = budget.to_string_lossy().into_owned();
    let actual = gate(
        "app_complexity_budget.py",
        &strings(&["--budget", &budget_text, "--update"]),
        None,
        &HashMap::new(),
    );
    case.check("re-baseline", CLEAN, actual);
    let actual = gate(
        "app_complexity_budget.py",
        &strings(&["--budget", &budget_text]),
        None,
        &HashMap::new(),
    );
    case.check("within budget", CLEAN, actual);
    let text = fs::read_to_string(&budget).map_err(|error| error.to_string())?;
    let marker = "loc = ";
    let Some(at) = text.rfind(marker) else {
        case.failures
            .push("fixture budget has no loc ceiling".to_string());
        return Ok(case);
    };
    let start = at + marker.len();
    let mut end = start;
    for ch in text[start..].chars() {
        if ch.is_ascii_digit() {
            end += ch.len_utf8();
        } else {
            break;
        }
    }
    let value = text[start..end]
        .parse::<i64>()
        .map_err(|error| format!("fixture budget loc parse: {error}"))?;
    let lowered = format!("{}{}{}", &text[..start], value - 1, &text[end..]);
    write_file(&budget, &lowered)?;
    let actual = gate(
        "app_complexity_budget.py",
        &strings(&["--budget", &budget_text]),
        None,
        &HashMap::new(),
    );
    case.check("over ceiling", VIOLATION, actual);
    Ok(case)
}

pub(super) fn gb7_desktop(tmp: &Path) -> Result<Case, String> {
    let mut case = Case::new("gb7-desktop-features");
    let source = root_dir().join("desktop").join("gb7").join("features.json");
    let raw = fs::read_to_string(&source).map_err(|error| error.to_string())?;
    let record = serde_json::from_str::<Value>(&raw)
        .map_err(|error| error.to_string())?;
    let copy = tmp.join("features.json");
    let pretty = format!(
        "{}\n",
        serde_json::to_string_pretty(&record).map_err(|error| error.to_string())?
    );
    write_file(&copy, &pretty)?;
    let copy_text = copy.to_string_lossy().into_owned();
    let actual = gate(
        "gb7_desktop_features_check.py",
        &strings(&["--record", &copy_text]),
        None,
        &HashMap::new(),
    );
    case.check("consistent", CLEAN, actual);
    let mut trimmed = record.as_object().cloned().unwrap_or_default();
    let features = record
        .get("features")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if features.is_empty() {
        case.failures
            .push("fixture features list is empty".to_string());
        return Ok(case);
    }
    trimmed.insert(
        "features".to_string(),
        Value::Array(features[1..].to_vec()),
    );
    let trimmed_pretty = format!(
        "{}\n",
        serde_json::to_string_pretty(&Value::Object(trimmed))
            .map_err(|error| error.to_string())?
    );
    write_file(&copy, &trimmed_pretty)?;
    let actual = gate(
        "gb7_desktop_features_check.py",
        &strings(&["--record", &copy_text]),
        None,
        &HashMap::new(),
    );
    case.check("feature dropped", VIOLATION, actual);
    Ok(case)
}

fn commit(repo: &Path, message: &str) {
    let _ = run_capture("git", &strings(&["add", "-A"]), Some(repo), &HashMap::new(), None);
    let _ = run_capture(
        "git",
        &strings(&[
            "-c",
            "user.email=gate@example.invalid",
            "-c",
            "user.name=gate",
            "commit",
            "-qm",
            message,
        ]),
        Some(repo),
        &HashMap::new(),
        None,
    );
}

fn rustfmt_available() -> bool {
    let path = env::var_os("PATH").unwrap_or_default();
    for directory in env::split_paths(&path) {
        if directory.join("rustfmt").is_file() {
            return true;
        }
    }
    false
}

pub(super) fn rust_syntax(tmp: &Path) -> Result<Case, String> {
    let mut case = Case::new("rust-syntax");
    if !rustfmt_available() {
        case.failures
            .push("rustfmt is not installed; the gate cannot be proven".to_string());
        return Ok(case);
    }
    let repo = tmp.join("repo");
    fs::create_dir_all(&repo).map_err(|error| error.to_string())?;
    let _ = run_capture(
        "git",
        &strings(&["init", "-q"]),
        Some(repo.as_path()),
        &HashMap::new(),
        None,
    );
    let source = repo.join("lib.rs");
    write_file(&source, "pub fn ok() -> u8 {\n    1\n}\n")?;
    commit(&repo, "clean");
    write_file(&source, "pub fn broken( -> u8 {\n")?;
    commit(&repo, "broken");
    let actual = shell_gate("verify-rust-syntax.sh", &strings(&["HEAD~1"]), &repo);
    case.check("unparsable", VIOLATION, actual);
    write_file(&source, "pub fn ok() -> u8 {\n    2\n}\n")?;
    commit(&repo, "fixed");
    let actual = shell_gate("verify-rust-syntax.sh", &strings(&["HEAD~1"]), &repo);
    case.check("parsable", CLEAN, actual);
    Ok(case)
}

pub(super) fn jwt_secret(tmp: &Path) -> Result<Case, String> {
    let mut case = Case::new("jwt-secret");
    let root = tmp.join("tree");
    let canonical = root
        .join("botserver")
        .join("crates")
        .join("botsecurity-core")
        .join("src")
        .join("jwt_secret.rs");
    write_file(
        &canonical,
        "pub const DEV_FALLBACK_SECRET: &str = \"dev-secret-key-change-in-production-minimum-32-chars\";\npub fn resolve_saas_jwt_secret() -> Result<String, JwtSecretError> {\n    let _ = std::env::var(\"JWT_SECRET\");\n    Ok(String::new())\n}\n",
    )?;
    let consumer = root.join("botserver").join("src").join("lib.rs");
    write_file(
        &consumer,
        "fn token() -> String {\n    botsecurity_core::verified_jwt::resolve_saas_jwt_secret().unwrap_or_default()\n}\n",
    )?;
    let vibe = root
        .join("botserver")
        .join("crates")
        .join("botvibe")
        .join("src")
        .join("domain_auth.rs");
    write_file(
        &vibe,
        "fn secret() -> String {\n    botsecurity_core::verified_jwt::resolve_saas_jwt_secret().unwrap_or_default()\n}\n",
    )?;
    let env = env_map(&[(
        "GB_JWT_SECRET_ROOT",
        root.to_string_lossy().into_owned(),
    )]);
    let actual = gate(
        "check_jwt_secret.py",
        &strings(&["--check"]),
        None,
        &env,
    );
    case.check("single resolver", CLEAN, actual);
    write_file(
        &vibe,
        "pub fn saas_jwt_secret() -> String {\n    std::env::var(\"SAAS_JWT_SECRET\").unwrap_or_else(|_| \"dev-secret-key-change-in-production-minimum-32-chars\".to_string())\n}\n",
    )?;
    let actual = gate(
        "check_jwt_secret.py",
        &strings(&["--check"]),
        None,
        &env,
    );
    case.check("duplicate resolver", VIOLATION, actual);
    let actual = gate(
        "check_jwt_secret.py",
        &strings(&["--self-test"]),
        None,
        &HashMap::new(),
    );
    case.check("self-test", CLEAN, actual);
    Ok(case)
}

