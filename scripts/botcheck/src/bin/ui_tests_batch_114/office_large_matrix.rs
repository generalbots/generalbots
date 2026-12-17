//! Rust port of botui/ui/suite/tests/webtest-office-large/30_complete.js.
//! Parses the shipped matrix declarations and checks completeness/cardinality
//! without executing the JavaScript harness.

use super::support::span;
use regex::Regex;
use std::collections::BTreeSet;

const MATRIX_JS: &str = "botui/ui/suite/tests/webtest-office-large/01_matrix.js";
const APP_TESTS: &[&str] = &[
    "botui/ui/suite/tests/webtest-office-large/10_docs.js",
    "botui/ui/suite/tests/webtest-office-large/11_sheet.js",
    "botui/ui/suite/tests/webtest-office-large/12_slides.js",
];

fn capture_list(section: &str, pattern: &str) -> Vec<String> {
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            return Vec::new();
        }
    };
    let mut out = Vec::new();
    for caps in rx.captures_iter(section) {
        if let Some(m) = caps.get(1) {
            out.push(m.as_str().to_string());
        }
    }
    out
}

fn matrix_rows() -> Vec<(String, String, String)> {
    let mut rows = Vec::new();
    let cell_rx = match Regex::new(
        r#"H\.matrixCell\(\s*"([^"]+)",\s*"([^"]+)",\s*"([^"]+)""#,
    ) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad matrixCell regex: {error}");
            return rows;
        }
    };
    for rel in APP_TESTS {
        let text = super::support::read(rel);
        for caps in cell_rx.captures_iter(&text) {
            let app = match caps.get(1) {
                Some(m) => m.as_str(),
                None => continue,
            };
            let cap = match caps.get(2) {
                Some(m) => m.as_str(),
                None => continue,
            };
            let status = match caps.get(3) {
                Some(m) => m.as_str(),
                None => continue,
            };
            rows.push((app.to_string(), cap.to_string(), status.to_string()));
        }
    }
    rows
}

#[test]
fn matrix_completeness_matches_three_apps_by_five_capabilities() {
    let matrix_src = super::support::read(MATRIX_JS);
    let caps_section = span(&matrix_src, "var CAPABILITIES =", "var APPS =");
    let apps_section = span(&matrix_src, "var APPS =", "var PATTERNS =");
    let caps = capture_list(&caps_section, r#"\{\s*id:\s*"([^"]+)""#);
    let apps = capture_list(&apps_section, r#"\{\s*id:\s*"([^"]+)""#);
    let rows = matrix_rows();

    assert_eq!(apps.len(), 3, "expected Docs/Sheets/Slides app declarations");
    assert_eq!(caps.len(), 5, "expected five capability declarations");
    assert_eq!(
        rows.len(),
        apps.len() * caps.len(),
        "declared matrix row count must equal app x capability cells"
    );

    let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
    let mut problems: Vec<String> = Vec::new();
    for app in &apps {
        for cap in &caps {
            let key = format!("{app}|{cap}");
            let matches: Vec<&(String, String, String)> = rows
                .iter()
                .filter(|row| &row.0 == app && &row.1 == cap)
                .collect();
            if matches.len() != 1 {
                problems.push(format!(
                    "{key} registered {} times (expected 1)",
                    matches.len()
                ));
            }
            if matches.len() == 1 {
                let status = matches[0].2.as_str();
                if !["PASS", "GAP", "FAIL"].contains(&status) {
                    problems.push(format!("{key} has invalid status {status}"));
                }
            }
            seen.insert((app.clone(), cap.clone()));
        }
    }
    for row in &rows {
        if !seen.contains(&(row.0.clone(), row.1.clone())) {
            problems.push(format!("unexpected matrix row {}|{}", row.0, row.1));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("; "));
}
