use super::util::{normalize_long_equals, repo_root, take_value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

struct IgnoreEntry {
    id: String,
}

fn toml_get<'a>(value: &'a toml::Value, key: &str) -> Option<&'a toml::Value> {
    match value {
        toml::Value::Table(table) => table.get(key),
        _ => None,
    }
}

fn toml_truthy(value: &toml::Value) -> bool {
    match value {
        toml::Value::Boolean(v) => *v,
        toml::Value::Integer(v) => *v != 0,
        toml::Value::Float(v) => *v != 0.0,
        toml::Value::String(v) => !v.is_empty(),
        toml::Value::Array(v) => !v.is_empty(),
        toml::Value::Table(v) => !v.is_empty(),
        toml::Value::Datetime(_) => true,
    }
}

fn toml_py_str(value: Option<&toml::Value>, default: &str) -> String {
    match value {
        None => default.to_string(),
        Some(toml::Value::String(v)) => v.clone(),
        Some(toml::Value::Integer(v)) => v.to_string(),
        Some(toml::Value::Float(v)) => format!("{}", v),
        Some(toml::Value::Boolean(v)) => {
            if *v {
                "True".to_string()
            } else {
                "False".to_string()
            }
        }
        Some(other) => format!("{:?}", other),
    }
}

fn load_deny_toml(path: &Path) -> Result<Vec<IgnoreEntry>, String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let data: toml::Value = toml::from_str(&text).map_err(|e| e.to_string())?;
    let advisories = toml_get(&data, "advisories");
    let ignores_value = advisories.and_then(|a| toml_get(a, "ignore"));
    let mut ignores: Vec<IgnoreEntry> = Vec::new();
    if let Some(toml::Value::Array(items)) = ignores_value {
        for item in items {
            match item {
                toml::Value::Table(_) => {
                    let rid = toml_get(item, "id");
                    let truthy = rid.map(toml_truthy).unwrap_or(false);
                    if !truthy {
                        continue;
                    }
                    let id = toml_py_str(rid, "");
                    ignores.push(IgnoreEntry { id });
                }
                toml::Value::String(value) => ignores.push(IgnoreEntry { id: value.clone() }),
                _ => {}
            }
        }
    }
    Ok(ignores)
}

fn git_head(path: &Path) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(path)
        .args(["rev-parse", "HEAD"])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

fn print_advisory_db_commit(path: Option<&Path>) {
    if let Some(path) = path {
        if path.exists() {
            match git_head(path) {
                Some(commit) => {
                    println!("advisory-db-path: {}", path.display());
                    println!("advisory-db-commit: {}", commit);
                }
                None => {
                    println!("advisory-db-path: {}", path.display());
                    println!("advisory-db-commit: (not a git repo or unknown)");
                }
            }
            return;
        }
    }
    println!("advisory-db-path: (default cargo-deny location)");
    println!("advisory-db-commit: (unknown; run cargo-deny to resolve)");
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_files(&path, out);
            } else if path.is_file() {
                out.push(path);
            }
        }
    }
}

fn find_advisory_files(db: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = Vec::new();
    let mut crates_files: Vec<PathBuf> = Vec::new();
    collect_files(&db.join("crates"), &mut crates_files);
    for path in &crates_files {
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        if name.starts_with("RUSTSEC-") && name.ends_with(".toml") {
            files.push(path.clone());
        }
    }
    if let Ok(entries) = fs::read_dir(db.join("advisories")) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.ends_with(".toml") {
                    files.push(path);
                }
            }
        }
    }
    for path in &crates_files {
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        if name.starts_with("RUSTSEC-") && name.ends_with(".md") {
            files.push(path.clone());
        }
    }
    if files.is_empty() {
        let mut all: Vec<PathBuf> = Vec::new();
        collect_files(db, &mut all);
        for path in &all {
            let name = path
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            if name.starts_with("RUSTSEC-") && name.ends_with(".toml") {
                files.push(path.clone());
            }
        }
        for path in &all {
            let name = path
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            if name.starts_with("RUSTSEC-") && name.ends_with(".md") {
                files.push(path.clone());
            }
        }
    }
    let mut seen: HashSet<String> = HashSet::new();
    let mut unique: Vec<PathBuf> = Vec::new();
    files.sort_by_key(|p| p.to_string_lossy().to_string());
    for path in files {
        let key = path.to_string_lossy().to_string();
        if seen.insert(key) {
            unique.push(path);
        }
    }
    unique
}

fn parse_advisory_file(path: &Path) -> Option<toml::Value> {
    let text = fs::read_to_string(path).ok()?;
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    if extension == "toml" {
        return toml::from_str(&text).ok();
    }
    if extension == "md" && text.starts_with("---") {
        let rest = &text[3..];
        if let Some(index) = rest.find("---") {
            let frontmatter = &rest[..index];
            return toml::from_str(frontmatter).ok();
        }
    }
    None
}

fn is_withdrawn(doc: &toml::Value) -> bool {
    if let Some(advisory) = toml_get(doc, "advisory") {
        if toml_truthy(advisory) {
            if let Some(withdrawn) = toml_get(advisory, "withdrawn") {
                if toml_truthy(withdrawn) {
                    return true;
                }
            }
        }
    }
    if let Some(withdrawn) = toml_get(doc, "withdrawn") {
        if toml_truthy(withdrawn) {
            return true;
        }
    }
    false
}

fn stale_ignore_check(ignores: &[IgnoreEntry], db: Option<&Path>) -> Vec<String> {
    let mut errors: Vec<String> = Vec::new();
    let db = match db {
        Some(path) if path.exists() => path,
        _ => {
            eprintln!("WARN: no advisory DB path provided; skipping stale-ignore DB check (cannot verify withdrawn/missing).");
            return errors;
        }
    };
    let files = find_advisory_files(db);
    let mut id_to_docs: HashMap<String, Vec<PathBuf>> = HashMap::new();
    for file in &files {
        let name = file
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        for ig in ignores {
            if name.contains(ig.id.as_str()) {
                id_to_docs
                    .entry(ig.id.clone())
                    .or_default()
                    .push(file.clone());
            }
        }
    }
    for ig in ignores {
        let paths = id_to_docs.get(&ig.id).cloned().unwrap_or_default();
        if paths.is_empty() {
            errors.push(format!(
                "STALE: ignore entry '{}' not found in advisory DB at {} (may be removed/fixed upstream). Remove it from deny.toml.",
                ig.id,
                db.display()
            ));
            continue;
        }
        let mut withdrawn_any = false;
        let mut found_valid = false;
        for path in &paths {
            let doc = match parse_advisory_file(path) {
                Some(doc) => doc,
                None => continue,
            };
            if is_withdrawn(&doc) {
                withdrawn_any = true;
            } else {
                found_valid = true;
            }
        }
        if !found_valid && withdrawn_any {
            errors.push(format!(
                "STALE/WITHDRAWN: ignore entry '{}' is marked withdrawn in advisory DB ({}). Remove it from deny.toml.",
                ig.id,
                paths
                    .first()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default()
            ));
        }
    }
    errors
}

fn run_cargo_deny_advisories(root: &Path, db: Option<&Path>) -> i32 {
    println!("\n== Running: cargo-deny --all-features check advisories ==");
    let mut command = Command::new("cargo-deny");
    command
        .args(["--all-features", "check", "advisories"])
        .current_dir(root);
    if let Some(path) = db {
        command.env("RUSTSEC_ADVISORY_DB_PATH", path);
    }
    match command.status() {
        Ok(status) => {
            if status.success() {
                0
            } else {
                status.code().unwrap_or(1)
            }
        }
        Err(error) => {
            if error.kind() == std::io::ErrorKind::NotFound {
                eprintln!("cargo-deny not found on PATH; cannot run live advisory check.");
                eprintln!(
                    "Install cargo-deny or run in CI. For offline DB stale checks, pass --advisory-db-path."
                );
                2
            } else {
                eprintln!("cargo-deny failed to start: {}", error);
                2
            }
        }
    }
}

pub fn audit_report_main(raw_args: Vec<String>) -> i32 {
    let args = normalize_long_equals(raw_args);
    let mut root_opt: Option<PathBuf> = None;
    let mut deny_opt: Option<PathBuf> = None;
    let mut db_opt: Option<PathBuf> = None;
    let mut skip_cargo_deny = false;
    let mut help_summary = false;
    let mut i = 0usize;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--skip-cargo-deny" => skip_cargo_deny = true,
            "--help-summary" => help_summary = true,
            "--repo-root" => match take_value(&args, &mut i, arg) {
                Ok(v) => root_opt = Some(PathBuf::from(v)),
                Err(msg) => { eprintln!("audit-report.py: error: {}", msg); return 2; }
            },
            "--deny-toml" => match take_value(&args, &mut i, arg) {
                Ok(v) => deny_opt = Some(PathBuf::from(v)),
                Err(msg) => { eprintln!("audit-report.py: error: {}", msg); return 2; }
            },
            "--advisory-db-path" => match take_value(&args, &mut i, arg) {
                Ok(v) => db_opt = Some(PathBuf::from(v)),
                Err(msg) => { eprintln!("audit-report.py: error: {}", msg); return 2; }
            },
            _ => {
                eprintln!("audit-report.py: error: unrecognized arguments: {}", arg);
                return 2;
            }
        }
        i += 1;
    }
    if help_summary {
        println!("audit-report.py: reports RustSec advisory DB commit and checks deny.toml ignore staleness.");
        return 0;
    }
    let repo = root_opt.unwrap_or_else(repo_root);
    let deny_path = deny_opt.unwrap_or_else(|| repo.join("deny.toml"));
    println!("== audit-report.py ==");
    println!("repo-root: {}", repo.display());
    println!("deny-toml: {}", deny_path.display());
    let ignores = match load_deny_toml(&deny_path) {
        Ok(ignores) => ignores,
        Err(error) => {
            eprintln!("ERROR: failed to read {}: {}", deny_path.display(), error);
            return 2;
        }
    };
    println!("deny.toml ignore entries: {}", ignores.len());
    for ig in &ignores {
        println!("  - {}", ig.id);
    }
    print_advisory_db_commit(db_opt.as_deref());
    let stale_errors = stale_ignore_check(&ignores, db_opt.as_deref());
    if !stale_errors.is_empty() {
        eprintln!("\nStale ignore check: FAIL");
        for error in &stale_errors {
            eprintln!("  {}", error);
        }
        return 1;
    }
    println!("\nStale ignore check: OK");
    if skip_cargo_deny {
        println!("Skipping cargo-deny run (--skip-cargo-deny).");
        return 0;
    }
    let rc = run_cargo_deny_advisories(&repo, db_opt.as_deref());
    if rc != 0 {
        eprintln!("\ncargo-deny advisories check failed (exit {}).", rc);
        return 1;
    }
    println!("\ncargo-deny advisories check: OK");
    0
}
