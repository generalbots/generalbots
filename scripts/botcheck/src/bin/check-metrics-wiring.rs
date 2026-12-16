//! Guard #2459: office telemetry hooks must be defined, called and registered.

use regex::Regex;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const HOOKS: [&str; 4] = ["track_office_workbook_memory", "track_office_export", "track_office_recalc", "track_route_latency"];
const BOTSERVER_REL: &str = "botserver";
const BOTCORE_REL: &str = "botserver/crates/botcore";
const ANALYTICS_REL: &str = "botserver/crates/botcore/src/shared/analytics";
const COLLECT_REL: &str = "botserver/crates/botcore/src/shared/analytics/collect.rs";
const SUB_ROUTES_REL: &str = "botserver/src/main_module/routes/feature_merge_office/sub_routes.rs";
const RBAC_REL: &str = "botserver/crates/botsecurity-auth/src/rbac_middleware/routes_user/app_routes.rs";

fn strip_cfg_test(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut masked: Vec<&str> = lines.clone();
    let mut index = 0usize;
    while index < lines.len() {
        if lines[index].trim_start().starts_with("#[cfg(test)]") {
            masked[index] = "";
            index += 1;
            while index < lines.len() && lines[index].trim_start().starts_with("#[") {
                masked[index] = "";
                index += 1;
            }
            if index >= lines.len() {
                break;
            }
            let mut item = lines[index];
            masked[index] = "";
            index += 1;
            if !item.contains('{') {
                while index < lines.len() && !item.contains(';') {
                    item = lines[index];
                    masked[index] = "";
                    index += 1;
                }
                continue;
            }
            let mut depth = item.matches('{').count() as i32 - item.matches('}').count() as i32;
            while index < lines.len() && depth > 0 {
                depth += lines[index].matches('{').count() as i32 - lines[index].matches('}').count() as i32;
                masked[index] = "";
                index += 1;
            }
            continue;
        }
        index += 1;
    }
    masked.join("\n")
}

fn line_of(text: &str, offset: usize) -> usize {
    text[..offset].bytes().filter(|&b| b == b'\n').count() + 1
}

fn walk_rs(base: &Path, dir: &Path, files: &mut Vec<PathBuf>) -> Result<(), Box<dyn std::error::Error>> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            walk_rs(base, &path, files)?;
        } else if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("rs") {
            if let Ok(relative) = path.strip_prefix(base) {
                files.push(relative.to_path_buf());
            }
        }
    }
    Ok(())
}

fn read_text(root: &Path, rel: &str, errors: &mut Vec<String>) -> Option<String> {
    let path = root.join(rel);
    if !path.is_file() {
        errors.push(format!("MISSING file: {rel}"));
        return None;
    }
    match fs::read_to_string(&path) {
        Ok(text) => Some(text),
        Err(error) => {
            errors.push(format!("UNREADABLE file: {rel} ({error})"));
            None
        }
    }
}

fn rust_files(root: &Path, base_rel: &str, exclude_analytics: bool, errors: &mut Vec<String>) -> Vec<PathBuf> {
    let base = root.join(base_rel);
    if !base.is_dir() {
        errors.push(format!("MISSING directory: {base_rel}"));
        return Vec::new();
    }
    let mut files = Vec::new();
    if let Err(error) = walk_rs(root, &base, &mut files) {
        errors.push(format!("UNREADABLE directory: {base_rel} ({error})"));
        return Vec::new();
    }
    files.sort();
    if exclude_analytics {
        let analytics = root.join(ANALYTICS_REL);
        files.retain(|path| !root.join(path).starts_with(&analytics));
    }
    files
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let root = match env::var("METRICS_WIRING_ROOT") {
        Ok(value) => PathBuf::from(value),
        Err(_) => Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."),
    };
    let mut errors = Vec::new();
    let mut evidence = Vec::new();
    let collect = read_text(&root, COLLECT_REL, &mut errors);
    let sub_routes = read_text(&root, SUB_ROUTES_REL, &mut errors);
    let rbac = read_text(&root, RBAC_REL, &mut errors);
    let botcore_files = rust_files(&root, BOTCORE_REL, false, &mut errors);
    let call_files = rust_files(&root, BOTSERVER_REL, true, &mut errors);
    let _ = collect;
    for hook in HOOKS {
        let def_re = Regex::new(&format!(r"\bfn\s+{}\s*\(", regex::escape(hook)))?;
        let call_re = Regex::new(&format!(r"\b{}\s*\(", regex::escape(hook)))?;
        let mut definition: Option<String> = None;
        for path in &botcore_files {
            let Ok(text) = fs::read_to_string(root.join(path)) else {
                errors.push(format!("UNREADABLE file: {} (read error)", path.display()));
                continue;
            };
            let clean = strip_cfg_test(&text);
            if let Some(found) = def_re.find(&clean) {
                definition = Some(format!("{}:{}", path.to_string_lossy().replace('\\', "/"), line_of(&clean, found.start())));
                break;
            }
        }
        match &definition {
            Some(value) => evidence.push(format!("{hook}() defined at {value}")),
            None => errors.push(format!("MISSING fn definition of {hook}() under {BOTCORE_REL}")),
        }
        let mut call_sites = Vec::new();
        for path in &call_files {
            let Ok(text) = fs::read_to_string(root.join(path)) else {
                errors.push(format!("UNREADABLE file: {} (read error)", path.display()));
                continue;
            };
            let clean = strip_cfg_test(&text);
            if let Some(found) = call_re.find(&clean) {
                call_sites.push(format!("{}:{}", path.to_string_lossy().replace('\\', "/"), line_of(&clean, found.start())));
            }
        }
        if call_sites.is_empty() {
            errors.push(format!("MISSING call site for {hook}() outside {ANALYTICS_REL} - the hook is defined but no production code invokes it"));
        } else {
            evidence.push(format!("{hook}() called at {}", call_sites.join(", ")));
        }
    }
    if let Some(sub) = sub_routes {
        let canonical_re = Regex::new(r"(?s)\.merge\([^;]{0,400}?configure_canonical\s*\(\s*\)")?;
        let clean = strip_cfg_test(&sub);
        if let Some(found) = canonical_re.find(&clean) {
            evidence.push(format!("configure_canonical() merged at {SUB_ROUTES_REL}:{}", line_of(&clean, found.start())));
        } else {
            errors.push(format!("MISSING registration: configure_canonical() is not merged in {SUB_ROUTES_REL}"));
        }
    }
    if let Some(rbac_text) = rbac {
        let clean = strip_cfg_test(&rbac_text);
        for route in ["/metrics", "/api/metrics"] {
            let perm_re = Regex::new(&format!(r#"RoutePermission::new\(\s*"{}\s*,\s*"GET""#, regex::escape(route)))?;
            if let Some(found) = perm_re.find(&clean) {
                evidence.push(format!("RBAC GET {route} at {RBAC_REL}:{}", line_of(&clean, found.start())));
            } else {
                errors.push(format!("MISSING RBAC GET permission for {route} in {RBAC_REL}"));
            }
        }
    }
    if !errors.is_empty() {
        println!("check_metrics_wiring: FAIL");
        for message in errors {
            println!("  - {message}");
        }
        Ok(ExitCode::FAILURE)
    } else {
        for message in evidence {
            println!("  OK {message}");
        }
        println!("check_metrics_wiring: OK - {} hooks defined and called, canonical scrape route merged, both RBAC GET permissions present", HOOKS.len());
        Ok(ExitCode::SUCCESS)
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => { eprintln!("check_metrics_wiring: {error}"); ExitCode::FAILURE }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_cfg_test_blocks() {
        let text = "fn ok() {}\n#[cfg(test)]\nmod tests {\n fn inner() {}\n}\nfn after() {}\n";
        let clean = strip_cfg_test(text);
        assert!(clean.contains("fn ok()"));
        assert!(clean.contains("fn after()"));
        assert!(!clean.contains("fn inner"));
    }
}
