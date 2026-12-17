//! Port of webtest-office-fidelity/30_coverage.js.
//!
//! The JS module contains no `staticTest`; it builds the feature coverage
//! matrix from recorded result names and exports `buildMatrix`. This port
//! reproduces that pure model and pins the matrix status/evidence rules.

use super::support::{require_text, suite};
use regex::Regex;
use std::collections::HashMap;

const DOCX_FEATURES: &[&str] = &[
    "paragraphs",
    "tables",
    "text",
    "bold",
    "italic",
    "underline",
    "hyperlinks",
    "images",
    "charts",
    "footnotes",
    "tracked_changes",
    "comments",
    "numbering",
];

const PPTX_FEATURES: &[&str] = &[
    "slides", "shapes", "tables", "text", "bold", "italic", "underline", "images", "charts",
    "masters",
];

const XLSX_FEATURES: &[&str] = &[
    "sheets",
    "rows",
    "cells",
    "formulas",
    "shared_strings",
    "tables",
    "text",
    "bold",
    "italic",
    "underline",
    "comments",
];

const FEATURES: &[(&str, &[&str])] = &[
    ("docx", DOCX_FEATURES),
    ("pptx", PPTX_FEATURES),
    ("xlsx", XLSX_FEATURES),
];

#[derive(Clone, Debug, PartialEq, Eq)]
struct ResultRow {
    name: String,
    status: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CoverageRow {
    app: String,
    feature: String,
    status: String,
    evidence: String,
}

#[derive(Default)]
struct Bucket {
    pass: usize,
    degraded: usize,
    fail: usize,
}

fn build_matrix(results: &[ResultRow]) -> Vec<CoverageRow> {
    let token = match Regex::new(r"\[(docx|pptx|xlsx):([a-z_]+)\]") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad coverage token regex: {error}");
            return Vec::new();
        }
    };
    let mut buckets: HashMap<String, Bucket> = HashMap::new();
    for result in results {
        for caps in token.captures_iter(&result.name) {
            let kind = match caps.get(1) {
                Some(found) => found.as_str(),
                None => continue,
            };
            let feature = match caps.get(2) {
                Some(found) => found.as_str(),
                None => continue,
            };
            let key = format!("{kind}:{feature}");
            let bucket = buckets.entry(key).or_default();
            match result.status.as_str() {
                "PASS" => bucket.pass += 1,
                "DEGRADED" => bucket.degraded += 1,
                "FAIL" => bucket.fail += 1,
                _ => {}
            }
        }
    }

    let mut rows = Vec::new();
    for &(kind, features) in FEATURES {
        for &feature in features {
            let key = format!("{kind}:{feature}");
            let mut status = "untested".to_string();
            let mut evidence = "no offline check".to_string();
            if let Some(bucket) = buckets.get(&key) {
                status = if bucket.fail > 0 {
                    "failing".to_string()
                } else if bucket.degraded > 0 {
                    "degraded".to_string()
                } else if bucket.pass > 0 {
                    "supported".to_string()
                } else {
                    "untested".to_string()
                };
                evidence = format!(
                    "{} PASS / {} DEGRADED / {} FAIL",
                    bucket.pass, bucket.degraded, bucket.fail
                );
            }
            rows.push(CoverageRow {
                app: kind.to_string(),
                feature: feature.to_string(),
                status,
                evidence,
            });
        }
    }
    rows
}

fn result(name: &str, status: &str) -> ResultRow {
    ResultRow {
        name: name.to_string(),
        status: status.to_string(),
    }
}

fn find_row<'a>(rows: &'a [CoverageRow], app: &str, feature: &str, label: &str) -> &'a CoverageRow {
    match rows
        .iter()
        .find(|row| row.app.as_str() == app && row.feature.as_str() == feature)
    {
        Some(row) => row,
        None => {
            assert!(false, "{label}: missing row {app}:{feature}");
            &rows[0]
        }
    }
}

#[test]
fn coverage_source_contract_and_schema() {
    let coverage = suite("tests/webtest-office-fidelity/30_coverage.js");
    require_text(&coverage, "function buildMatrix(results)", "matrix builder ships");
    require_text(
        &coverage,
        "features.FEATURES[kind]",
        "matrix iterates the fixed feature schema",
    );
    require_text(
        &coverage,
        "h.setCoverage(buildMatrix(h.results()));",
        "builder consumes recorded results",
    );
    require_text(
        &coverage,
        "module.exports = { buildMatrix: buildMatrix };",
        "builder exported",
    );
    require_text(
        &coverage,
        "Gap: licensed de-identified corpus (100+ files/format) is out of scope offline.",
        "offline corpus gap note recorded",
    );
    assert_eq!(
        FEATURES.iter().map(|(_, items)| items.len()).sum::<usize>(),
        34,
        "feature schema has 34 rows"
    );
}

#[test]
fn coverage_matrix_classifies_fail_degraded_pass_and_untested_rows() {
    let results = vec![
        result("[STATIC] [docx:paragraphs] supported", "PASS"),
        result("[STATIC] [docx:paragraphs] degraded", "DEGRADED"),
        result("extra [docx:paragraphs] wording", "PASS"),
        result("[docx:tables] stale", "FAIL"),
        result("[docx:text] ok", "PASS"),
        result("[pptx:slides] ok", "PASS"),
        result("[xlsx:sheets] partial", "DEGRADED"),
        result("[docx:unknown_feature] ignored", "PASS"),
        result("[pdf:text] ignored kind", "PASS"),
    ];
    let rows = build_matrix(&results);
    assert_eq!(rows.len(), 34, "one row per schema feature");

    let paragraphs = find_row(&rows, "docx", "paragraphs", "paragraphs");
    assert_eq!(paragraphs.status, "degraded");
    assert_eq!(paragraphs.evidence, "2 PASS / 1 DEGRADED / 0 FAIL");

    let tables = find_row(&rows, "docx", "tables", "tables");
    assert_eq!(tables.status, "failing");
    assert_eq!(tables.evidence, "0 PASS / 0 DEGRADED / 1 FAIL");

    let text = find_row(&rows, "docx", "text", "text");
    assert_eq!(text.status, "supported");
    assert_eq!(text.evidence, "1 PASS / 0 DEGRADED / 0 FAIL");

    let slides = find_row(&rows, "pptx", "slides", "slides");
    assert_eq!(slides.status, "supported");

    let sheets = find_row(&rows, "xlsx", "sheets", "sheets");
    assert_eq!(sheets.status, "degraded");
    assert_eq!(sheets.evidence, "0 PASS / 1 DEGRADED / 0 FAIL");

    let masters = find_row(&rows, "pptx", "masters", "masters");
    assert_eq!(masters.status, "untested");
    assert_eq!(masters.evidence, "no offline check");

    assert_no_unknown_rows(&rows);
}

#[test]
fn coverage_matrix_is_all_untested_without_matching_results() {
    let rows = build_matrix(&[]);
    assert_eq!(rows.len(), 34);
    assert!(
        rows.iter().all(|row| row.status == "untested"),
        "empty result set leaves every feature untested"
    );
    assert!(
        rows.iter().all(|row| row.evidence == "no offline check"),
        "empty result set uses the no-check evidence"
    );
    assert_no_unknown_rows(&rows);
}

fn assert_no_unknown_rows(rows: &[CoverageRow]) {
    for row in rows {
        let mut known = false;
        for &(kind, features) in FEATURES {
            if kind == row.app.as_str() && features.contains(&row.feature.as_str()) {
                known = true;
            }
        }
        assert!(known, "unexpected row {}:{}", row.app, row.feature);
    }
}
