//! Guard: fail when OSV reports an advisory not in the dated allowlist.

use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const DEFAULT_ALLOWLIST: &str = "scripts/osv_allowlist.txt";

fn load_allowlist_text(text: &str, allow_empty: bool) -> Result<BTreeSet<String>, String> {
    let mut allowed = BTreeSet::new();
    for raw in text.lines() {
        let line = raw.split_once('#').map(|(head, _)| head).unwrap_or(raw).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(advisory) = line.split_whitespace().next() {
            allowed.insert(advisory.to_string());
        }
    }
    if allowed.is_empty() && !allow_empty {
        return Err("contains no advisory IDs".to_string());
    }
    Ok(allowed)
}

fn parse_osv(report: &Value) -> Result<BTreeMap<String, BTreeSet<String>>, String> {
    let Some(results_value) = report.get("results") else {
        return Err("report has no `results` key; pass osv-scanner JSON (`--format json`), not SARIF".to_string());
    };
    let mut found: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let results = match results_value {
        Value::Array(items) => items,
        Value::Null => return Ok(found),
        _ => return Err("report `results` is not an array".to_string()),
    };
    for result in results {
        let Some(packages) = result.get("packages").and_then(Value::as_array) else { continue };
        for package in packages {
            let meta = package.get("package").and_then(Value::as_object);
            let name = meta.and_then(|m| m.get("name")).and_then(Value::as_str).unwrap_or("?");
            let version = meta.and_then(|m| m.get("version")).and_then(Value::as_str).unwrap_or("?");
            let label = format!("{name}@{version}");
            let mut advisory_ids: BTreeSet<String> = BTreeSet::new();
            if let Some(groups) = package.get("groups").and_then(Value::as_array) {
                for group in groups {
                    if let Some(ids) = group.get("ids").and_then(Value::as_array) {
                        for id in ids {
                            if let Some(text) = id.as_str() {
                                advisory_ids.insert(text.to_string());
                            }
                        }
                    }
                }
            }
            if let Some(vulnerabilities) = package.get("vulnerabilities").and_then(Value::as_array) {
                for vulnerability in vulnerabilities {
                    if let Some(id) = vulnerability.get("id").and_then(Value::as_str) {
                        if !id.is_empty() {
                            advisory_ids.insert(id.to_string());
                        }
                    }
                }
            }
            for advisory_id in advisory_ids {
                found.entry(advisory_id).or_default().insert(label.clone());
            }
        }
    }
    Ok(found)
}

fn self_test() -> bool {
    let mut ok = true;
    if load_allowlist_text("# comment\n\n", false).is_ok() {
        eprintln!("check_osv_allowlist --self-test: empty allowlist was accepted without --allow-empty");
        ok = false;
    }
    if load_allowlist_text("# comment\nRUSTSEC-2024-0001 # reason\n", true).map(|set| set.len()) != Ok(1) {
        eprintln!("check_osv_allowlist --self-test: dated entry was not loaded");
        ok = false;
    }
    let report: Value = serde_json::from_str(r#"{"results":[{"packages":[{"package":{"name":"demo","version":"1.0.0"},"groups":[{"ids":["GHSA-aaaa"]}]}]}]}"#).unwrap_or(Value::Null);
    match parse_osv(&report) {
        Ok(found) => {
            if !found.contains_key("GHSA-aaaa") || !found.get("GHSA-aaaa").is_some_and(|pkgs| pkgs.contains("demo@1.0.0")) {
                eprintln!("check_osv_allowlist --self-test: advisory/package parsing failed");
                ok = false;
            }
        }
        Err(error) => {
            eprintln!("check_osv_allowlist --self-test: parse failed: {error}");
            ok = false;
        }
    }
    if parse_osv(&serde_json::json!({})).is_ok() {
        eprintln!("check_osv_allowlist --self-test: SARIF-shaped report was accepted");
        ok = false;
    }
    if ok {
        println!("check_osv_allowlist --self-test: OK");
    }
    ok
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let args: Vec<String> = env::args().skip(1).collect();
    let mut report_path: Option<PathBuf> = None;
    let mut allowlist_path = root.join(DEFAULT_ALLOWLIST);
    let mut selftest = false;
    let mut allow_empty = false;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--report" => {
                index += 1;
                if let Some(value) = args.get(index) { report_path = Some(PathBuf::from(value)); } else { return Ok(ExitCode::from(2)); }
            }
            "--allowlist" => {
                index += 1;
                if let Some(value) = args.get(index) { allowlist_path = PathBuf::from(value); } else { return Ok(ExitCode::from(2)); }
            }
            "--self-test" => selftest = true,
            "--allow-empty" => allow_empty = true,
            _ => return Ok(ExitCode::from(2)),
        }
        index += 1;
    }
    if selftest {
        return Ok(if self_test() { ExitCode::SUCCESS } else { ExitCode::FAILURE });
    }
    let Some(report_path) = report_path else {
        eprintln!("error: --report is required");
        return Ok(ExitCode::from(2));
    };
    let allowlist_text = match fs::read_to_string(&allowlist_path) {
        Ok(text) => text,
        Err(error) => {
            println!("error: cannot read allowlist {}: {error}", allowlist_path.display());
            return Ok(ExitCode::from(2));
        }
    };
    let allowed = match load_allowlist_text(&allowlist_text, allow_empty) {
        Ok(set) => set,
        Err(error) => {
            println!("error: cannot read allowlist {}: {error}", allowlist_path.display());
            return Ok(ExitCode::from(2));
        }
    };
    let report_text = match fs::read_to_string(&report_path) {
        Ok(text) => text,
        Err(error) => {
            println!("error: cannot read report {}: {error}", report_path.display());
            return Ok(ExitCode::from(2));
        }
    };
    let report: Value = match serde_json::from_str(&report_text) {
        Ok(value) => value,
        Err(error) => {
            println!("error: cannot read report {}: {error}", report_path.display());
            return Ok(ExitCode::from(2));
        }
    };
    if !report.is_object() {
        println!("error: {} is not an OSV JSON object", report_path.display());
        return Ok(ExitCode::from(2));
    }
    let found = match parse_osv(&report) {
        Ok(found) => found,
        Err(error) => {
            println!("error: {error}");
            return Ok(ExitCode::from(2));
        }
    };
    let unknown: Vec<(&String, &BTreeSet<String>)> = found.iter().filter(|(id, _)| !allowed.contains(*id)).collect();
    let stale: BTreeSet<String> = allowed.iter().filter(|id| !found.contains_key(*id)).cloned().collect();
    for (advisory, packages) in &unknown {
        let joined = packages.iter().cloned().collect::<Vec<_>>().join(", ");
        println!("error: {advisory} is not in {} (affects {joined})", allowlist_path.display());
        println!("       triage it, then add a dated entry with a reachability argument");
    }
    for advisory in &stale {
        println!("note: {advisory} is allowlisted but no longer reported (fixed or withdrawn?)");
    }
    if !unknown.is_empty() {
        println!("\n{} unknown advisory(ies); {} reported, {} allowlisted", unknown.len(), found.len(), allowed.len());
        Ok(ExitCode::FAILURE)
    } else {
        println!("ok: {} advisory(ies) reported, all covered by {} allowlisted entries ({} stale)", found.len(), allowed.len(), stale.len());
        Ok(ExitCode::SUCCESS)
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => { eprintln!("check-osv-allowlist: {error}"); ExitCode::FAILURE }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_packages_and_rejects_missing_results() {
        let report: Value = serde_json::from_str(r#"{"results":[{"packages":[{"package":{"name":"x","version":"2"},"vulnerabilities":[{"id":"GHSA-1"}]}]}]}"#).unwrap_or(Value::Null);
        let found = parse_osv(&report).unwrap_or_default();
        assert!(found.get("GHSA-1").is_some_and(|pkgs| pkgs.contains("x@2")));
        assert!(parse_osv(&serde_json::json!({"runs": []})).is_err());
    }
}
