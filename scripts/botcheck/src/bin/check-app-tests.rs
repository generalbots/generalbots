//! Guard #4019: offline utility-app smoke/journey contract.

use serde_json::json;
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const REQUIRED_APPS: [(&str, &str); 11] = [
    ("timer", "scripts/botcheck/tests/regressions/apps-ui/batch_90/timer.rs"),
    ("notes", "scripts/botcheck/tests/regressions/apps-ui/batch_89/notes.rs"),
    ("notepad", "scripts/botcheck/tests/regressions/apps-ui/batch_89/notepad.rs"),
    ("recycle", "scripts/botcheck/tests/regressions/apps-ui/batch_89/recycle.rs"),
    ("snapshot", "scripts/botcheck/tests/regressions/apps-ui/batch_89/snapshot.rs"),
    ("calculator", "scripts/botcheck/tests/regressions/apps-ui/batch_89/calculator.rs"),
    ("weather", "scripts/botcheck/tests/regressions/apps-ui/batch_90/weather.rs"),
    ("store", "scripts/botcheck/tests/regressions/apps-ui/batch_90/store.rs"),
    ("timeclock", "scripts/botcheck/tests/regressions/apps-ui/batch_90/timeclock.rs"),
    ("lists", "scripts/botcheck/tests/regressions/apps-ui/batch_89/lists.rs"),
    ("photos", "scripts/botcheck/tests/regressions/apps-ui/batch_89/photos.rs"),
];
const UTILITY_APPS: [&str; 12] = [
    "timer", "notes", "notepad", "recycle", "snapshot", "calculator", "weather",
    "store", "timeclock", "lists", "photos", "translation",
];
const STATUS_VALUES: [&str; 4] = ["available", "blocked", "failed", "untested"];

fn contract_rows(contract: &Path) -> Result<Vec<(String, String, String, String)>, String> {
    let text = fs::read_to_string(contract).map_err(|error| format!("cannot read {}: {error}", contract.display()))?;
    let value: toml::Value = toml::from_str(&text).map_err(|error| format!("cannot read {}: {error}", contract.display()))?;
    let apps = value.get("app").and_then(toml::Value::as_table).ok_or_else(|| "contract has no [app.<id>] records".to_string())?;
    let mut rows = Vec::new();
    for app in UTILITY_APPS {
        let entry = apps.get(app).and_then(toml::Value::as_table).ok_or_else(|| format!("{app}: missing contract record"))?;
        for kind in ["smoke", "journey"] {
            let status = entry.get(kind).and_then(toml::Value::as_str).unwrap_or("").trim().to_lowercase();
            let evidence = entry.get(&format!("{kind}_evidence")).and_then(toml::Value::as_str).unwrap_or("").trim().to_string();
            if !STATUS_VALUES.contains(&status.as_str()) {
                return Err(format!("{app}: {kind} has invalid status {status:?}"));
            }
            if evidence.is_empty() {
                return Err(format!("{app}: {kind}_evidence is required"));
            }
            if status != "available" {
                let reason = entry.get(&format!("{kind}_reason")).and_then(toml::Value::as_str).unwrap_or("").trim();
                if reason.is_empty() {
                    return Err(format!("{app}: {kind}_reason is required for {status}"));
                }
            }
            rows.push((app.to_string(), kind.to_string(), status, evidence));
        }
    }
    Ok(rows)
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let contract = root.join("issues/app-contracts/utility-apps.toml");
    let args: Vec<String> = env::args().skip(1).collect();
    let mut report: Option<PathBuf> = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--report" => {
                index += 1;
                if let Some(value) = args.get(index) {
                    report = Some(PathBuf::from(value));
                } else {
                    return Ok(ExitCode::from(2));
                }
            }
            _ => return Ok(ExitCode::from(2)),
        }
        index += 1;
    }
    let mut present = Vec::new();
    let mut missing = Vec::new();
    for (app, port) in REQUIRED_APPS {
        if root.join(port).is_file() {
            present.push((app, port));
        } else {
            missing.push((app, port));
        }
    }
    println!("utility app Rust port budget (#2418/#4175)");
    println!("  port dir: scripts/botcheck/tests/regressions/apps-ui/batch_89|batch_90");
    println!("  required: {}", REQUIRED_APPS.len());
    println!("  present : {}", present.len());
    for (app, port) in &present {
        println!("    ✓ {app} -> {port}");
    }
    if !missing.is_empty() {
        println!("  missing : {}", missing.len());
        for (app, port) in &missing {
            println!("    ✗ {app} (expected {port})");
        }
        return Ok(ExitCode::FAILURE);
    }
    let rows = match contract_rows(&contract) {
        Ok(rows) => rows,
        Err(error) => {
            eprintln!("  contract: ERROR: {error}");
            return Ok(ExitCode::FAILURE);
        }
    };
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for status in STATUS_VALUES {
        counts.insert(status, rows.iter().filter(|row| row.2 == status).count());
    }
    let summary: Vec<String> = counts.iter().map(|(key, value)| format!("{key}={value}")).collect();
    println!("  contract: {}", summary.join(", "));
    if let Some(path) = report {
        let rows_json: Vec<_> = rows
            .iter()
            .map(|(app, kind, status, evidence)| json!({"app": app, "kind": kind, "status": status, "evidence": evidence}))
            .collect();
        let payload = json!({"issue": 4019, "rows": rows_json});
        fs::write(&path, format!("{}\n", serde_json::to_string_pretty(&payload)?))?;
    }
    println!("  result  : OK (Rust ports and offline contract agree)");
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("check-app-tests: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utility_status_values_are_known() {
        assert!(STATUS_VALUES.contains(&"available"));
        assert!(!STATUS_VALUES.contains(&"done"));
    }
}
