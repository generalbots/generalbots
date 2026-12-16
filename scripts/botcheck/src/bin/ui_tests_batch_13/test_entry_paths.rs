use std::path::Path;

use serde_json::Value;

use super::{read_repo, repo_root};

#[derive(Debug, Default, PartialEq, Eq)]
struct PathReport {
    failures: Vec<String>,
    entries: usize,
    scripts: usize,
}

fn node_entries(command: &str) -> Vec<String> {
    let bytes = command.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            if &command[start..i] != "node" {
                continue;
            }
            if start > 0 {
                let prev = bytes[start - 1];
                if prev.is_ascii_alphanumeric() || prev == b'_' {
                    continue;
                }
            }
            let mut j = i;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j == i {
                continue;
            }
            let arg_start = j;
            let mut end = arg_start;
            while end < bytes.len() {
                let ch = bytes[end];
                if ch.is_ascii_whitespace() || matches!(ch, b'&' | b'|' | b';') {
                    break;
                }
                end += 1;
            }
            let raw = &command[arg_start..end];
            i = end;
            if raw.starts_with("--") {
                continue;
            }
            let trimmed = raw.trim_matches(|c| c == '\'' || c == '"');
            if trimmed.is_empty() || trimmed.contains('$') {
                continue;
            }
            out.push(trimmed.to_string());
        } else {
            i += 1;
        }
    }
    out
}

fn check_manifest<F>(manifest: &Value, package_dir: &Path, exists: F) -> PathReport
where
    F: Fn(&Path) -> bool,
{
    let mut report = PathReport::default();
    let scripts = match manifest.get("scripts").and_then(Value::as_object) {
        Some(scripts) => scripts,
        None => {
            report.failures.push("no scripts table".to_string());
            return report;
        }
    };
    for (name, value) in scripts {
        let command = match value.as_str() {
            Some(command) if !command.trim().is_empty() => command,
            _ => {
                report
                    .failures
                    .push(format!("script \"{name}\" is empty or not a string"));
                continue;
            }
        };
        report.scripts += 1;
        let mut matched = 0usize;
        for raw in node_entries(command) {
            matched += 1;
            report.entries += 1;
            let target = package_dir.join(&raw);
            if !exists(&target) {
                report.failures.push(format!(
                    "script \"{name}\" references a missing test file: {raw} (resolved: {})",
                    target.display()
                ));
            }
        }
        if matched == 0 {
            report.failures.push(format!(
                "script \"{name}\" has no \"node <path>\" entry to verify: {command}"
            ));
        }
    }
    if report.entries == 0 {
        report
            .failures
            .push(format!("no node test entries found in {}", package_dir.display()));
    }
    report
}

#[test]
fn test_entry_paths_all_package_scripts_resolve() -> Result<(), String> {
    let raw = read_repo("botui/package.json")?;
    let manifest: Value = serde_json::from_str(&raw).map_err(|e| format!("parse package.json: {e}"))?;
    let package_dir = repo_root().join("botui");
    let report = check_manifest(&manifest, &package_dir, |path| path.is_file());
    assert!(report.failures.is_empty(), "failures: {:?}", report.failures);
    assert!(report.entries > 0);
    assert!(report.scripts > 0);
    let test_script = manifest
        .pointer("/scripts/test")
        .and_then(Value::as_str)
        .ok_or("missing npm test script")?;
    assert!(test_script.contains("node tests/sheet_sort.test.js"));
    assert!(test_script.contains("node tests/test_entry_paths.test.js"));
    Ok(())
}

#[test]
fn test_entry_paths_parser_fixtures_and_edge_cases() {
    let manifest = serde_json::json!({
        "scripts": {
            "ok": "node tests/a.js && node --check ignored.js && node \"tests/b.js\"",
            "skip-var": "node $ENTRY && node --check only.js",
            "empty": "   ",
            "no-entry": "echo hello"
        }
    });
    let package_dir = Path::new("/package");
    let report = check_manifest(&manifest, package_dir, |path| {
        let text = path.to_string_lossy().into_owned();
        matches!(
            text.as_str(),
            "/package/tests/a.js" | "/package/tests/b.js" | "/package/$ENTRY"
        )
    });
    assert_eq!(report.scripts, 3);
    assert_eq!(report.entries, 2);
    assert!(report.failures.iter().any(|f| f.contains("script \"empty\" is empty")));
    assert!(report.failures.iter().any(|f| f.contains("script \"skip-var\" has no")));
    assert!(report.failures.iter().any(|f| f.contains("script \"no-entry\" has no")));

    let missing = serde_json::json!({
        "scripts": { "broken": "node tests/missing.test.js" }
    });
    let missing_report = check_manifest(&missing, package_dir, |_| false);
    assert_eq!(missing_report.entries, 1);
    assert!(missing_report.failures.iter().any(|f| f.contains("tests/missing.test.js")));
    assert!(missing_report
        .failures
        .iter()
        .any(|f| f.contains("resolved: /package/tests/missing.test.js")));

    let none = serde_json::json!({
        "scripts": { "check": "node --check src/only.js" }
    });
    let none_report = check_manifest(&none, package_dir, |_| true);
    assert_eq!(none_report.entries, 0);
    assert!(none_report.failures.iter().any(|f| f.contains("no \"node <path>\" entry")));
    assert!(none_report.failures.iter().any(|f| f.contains("no node test entries found")));
}
