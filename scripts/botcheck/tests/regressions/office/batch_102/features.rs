//! Port of webtest-office-fidelity/03_features.js.

use super::zip::{self, Archive};
use std::collections::{BTreeMap, BTreeSet};

pub const KINDS: &[&str] = &["docx", "pptx", "xlsx"];

pub const DOCX_FEATURES: &[&str] = &[
    "paragraphs", "tables", "text", "bold", "italic", "underline", "hyperlinks", "images",
    "charts", "footnotes", "tracked_changes", "comments", "numbering",
];

pub const PPTX_FEATURES: &[&str] = &[
    "slides", "shapes", "tables", "text", "bold", "italic", "underline", "images", "charts",
    "masters",
];

pub const XLSX_FEATURES: &[&str] = &[
    "sheets", "rows", "cells", "formulas", "shared_strings", "tables", "text", "bold", "italic",
    "underline", "comments",
];

pub fn features_for(kind: &str) -> &'static [&'static str] {
    match kind {
        "docx" => DOCX_FEATURES,
        "pptx" => PPTX_FEATURES,
        "xlsx" => XLSX_FEATURES,
        _ => &[],
    }
}

pub fn part_patterns(kind: &str) -> &'static [&'static str] {
    match kind {
        "docx" => &[
            "word/document.xml",
            "word/footnotes.xml",
            "word/comments.xml",
            "word/charts/chart",
        ],
        "pptx" => &[
            "ppt/presentation.xml",
            "ppt/slides/slide",
            "ppt/slideMasters/",
            "ppt/notesSlides/",
            "ppt/charts/chart",
        ],
        "xlsx" => &[
            "xl/workbook.xml",
            "xl/worksheets/sheet",
            "xl/sharedStrings.xml",
            "xl/tables/",
            "xl/comments",
            "xl/styles.xml",
        ],
        _ => &[],
    }
}

pub fn matching_parts(names: &[String], kind: &str) -> Vec<String> {
    let patterns = part_patterns(kind);
    let mut matched: Vec<String> = names
        .iter()
        .filter(|name| patterns.iter().any(|pattern| name.starts_with(pattern)))
        .cloned()
        .collect();
    // Keep master text after slide content regardless of ZIP entry order.
    matched.sort_by(|a, b| {
        a.starts_with("ppt/slideMasters/")
            .cmp(&b.starts_with("ppt/slideMasters/"))
            .then_with(|| a.cmp(b))
    });
    matched
}

fn count_across(parts: &[String], local: &str) -> u64 {
    parts
        .iter()
        .map(|xml| zip::count_tag(xml, local) as u64)
        .sum()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeatureVector {
    pub counts: BTreeMap<String, u64>,
    pub text: String,
    pub parts: Vec<String>,
}

impl FeatureVector {
    pub fn number(&self, name: &str) -> u64 {
        match self.counts.get(name) {
            Some(value) => *value,
            None => 0,
        }
    }
}

fn put(counts: &mut BTreeMap<String, u64>, name: &str, value: u64) {
    counts.insert(name.to_string(), value);
}

pub fn feature_vector(kind: &str, archive: &Archive) -> Result<FeatureVector, String> {
    if !KINDS.contains(&kind) {
        return Err(format!("unknown-kind:{kind}"));
    }
    let names = matching_parts(&archive.names, kind);
    let xml_parts: Vec<String> = names
        .iter()
        .filter_map(|name| zip::read_xml(&archive.files, name))
        .collect();
    let mut counts: BTreeMap<String, u64> = BTreeMap::new();
    for feature in features_for(kind) {
        if *feature != "text" {
            counts.insert((*feature).to_string(), 0);
        }
    }

    if kind == "docx" {
        put(&mut counts, "paragraphs", count_across(&xml_parts, "p"));
        put(&mut counts, "tables", count_across(&xml_parts, "tbl"));
        put(&mut counts, "bold", count_across(&xml_parts, "b"));
        put(&mut counts, "italic", count_across(&xml_parts, "i"));
        put(&mut counts, "underline", count_across(&xml_parts, "u"));
        put(&mut counts, "hyperlinks", count_across(&xml_parts, "hyperlink"));
        put(
            &mut counts,
            "images",
            count_across(&xml_parts, "drawing") + count_across(&xml_parts, "pict"),
        );
        put(&mut counts, "charts", count_across(&xml_parts, "chart"));
        put(&mut counts, "footnotes", count_across(&xml_parts, "footnote"));
        put(
            &mut counts,
            "tracked_changes",
            count_across(&xml_parts, "ins") + count_across(&xml_parts, "del"),
        );
        put(&mut counts, "comments", count_across(&xml_parts, "comment"));
        put(&mut counts, "numbering", count_across(&xml_parts, "numPr"));
    } else if kind == "pptx" {
        let slides = names
            .iter()
            .filter(|name| name.starts_with("ppt/slides/slide"))
            .count() as u64;
        let masters = names
            .iter()
            .filter(|name| name.starts_with("ppt/slideMasters/"))
            .count() as u64;
        let attr_across = |attr: &str, value: &str| -> u64 {
            xml_parts
                .iter()
                .map(|xml| zip::count_attr(xml, attr, value) as u64)
                .sum()
        };
        put(&mut counts, "slides", slides);
        put(&mut counts, "shapes", count_across(&xml_parts, "sp"));
        put(&mut counts, "tables", count_across(&xml_parts, "tbl"));
        put(&mut counts, "bold", attr_across("b", "1"));
        put(&mut counts, "italic", attr_across("i", "1"));
        put(&mut counts, "underline", attr_across("u", "sng"));
        put(&mut counts, "images", count_across(&xml_parts, "pic"));
        put(&mut counts, "charts", count_across(&xml_parts, "chart"));
        put(&mut counts, "masters", masters);
    } else {
        put(&mut counts, "sheets", count_across(&xml_parts, "sheet"));
        put(&mut counts, "rows", count_across(&xml_parts, "row"));
        put(&mut counts, "cells", count_across(&xml_parts, "c"));
        put(&mut counts, "formulas", count_across(&xml_parts, "f"));
        put(&mut counts, "shared_strings", count_across(&xml_parts, "si"));
        put(&mut counts, "tables", count_across(&xml_parts, "table"));
        put(&mut counts, "bold", count_across(&xml_parts, "b"));
        put(&mut counts, "italic", count_across(&xml_parts, "i"));
        put(&mut counts, "underline", count_across(&xml_parts, "u"));
        put(&mut counts, "comments", count_across(&xml_parts, "comment"));
    }
    let text = zip::text_of(&xml_parts);
    Ok(FeatureVector {
        counts,
        text,
        parts: names,
    })
}

pub fn score_number(before: f64, after: f64) -> f64 {
    if before == after {
        return 1.0;
    }
    let ceiling = before.max(after);
    if ceiling == 0.0 {
        return 1.0;
    }
    1.0 - (after - before).abs() / ceiling
}

pub fn score_text(before: &str, after: &str) -> f64 {
    if before == after {
        return 1.0;
    }
    let a: Vec<String> = before
        .to_lowercase()
        .split_whitespace()
        .map(|word| word.to_string())
        .collect();
    let b: Vec<String> = after
        .to_lowercase()
        .split_whitespace()
        .map(|word| word.to_string())
        .collect();
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    let set_b: BTreeSet<&str> = b.iter().map(|word| word.as_str()).collect();
    let hits = a
        .iter()
        .filter(|word| set_b.contains(word.as_str()))
        .count();
    let union = a.len() + b.len() - hits;
    if union == 0 {
        0.0
    } else {
        hits as f64 / union as f64
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ScoreValue {
    Number(u64),
    Text(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScoreRow {
    pub feature: String,
    pub before: ScoreValue,
    pub after: ScoreValue,
    pub score: f64,
    pub status: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScoreResult {
    pub overall: f64,
    pub rows: Vec<ScoreRow>,
}

pub fn score_vectors(before: &FeatureVector, after: &FeatureVector, kind: &str) -> ScoreResult {
    let mut rows = Vec::new();
    let mut total = 0.0f64;
    for name in features_for(kind) {
        let (score, status, before_value, after_value) = if *name == "text" {
            let score = score_text(&before.text, &after.text);
            let status = if score == 1.0 { "kept" } else { "changed" };
            (
                score,
                status,
                ScoreValue::Text(before.text.clone()),
                ScoreValue::Text(after.text.clone()),
            )
        } else {
            let a = before.number(name);
            let b = after.number(name);
            let score = score_number(a as f64, b as f64);
            let status = if score == 1.0 {
                "kept"
            } else if b < a {
                "dropped"
            } else {
                "added"
            };
            (
                score,
                status,
                ScoreValue::Number(a),
                ScoreValue::Number(b),
            )
        };
        rows.push(ScoreRow {
            feature: (*name).to_string(),
            before: before_value,
            after: after_value,
            score,
            status: status.to_string(),
        });
        total += score;
    }
    let overall = if rows.is_empty() {
        0.0
    } else {
        total / rows.len() as f64
    };
    ScoreResult { overall, rows }
}

#[test]
fn features_matching_parts_and_scoring_rules() {
    let names = vec![
        "ppt/notesSlides/notesSlide1.xml".to_string(),
        "ppt/slides/slide2.xml".to_string(),
        "ppt/slides/slide1.xml".to_string(),
        "ppt/slideMasters/slideMaster1.xml".to_string(),
        "ppt/media/image1.png".to_string(),
    ];
    assert_eq!(
        matching_parts(&names, "pptx"),
        vec![
            "ppt/notesSlides/notesSlide1.xml".to_string(),
            "ppt/slides/slide1.xml".to_string(),
            "ppt/slides/slide2.xml".to_string(),
            "ppt/slideMasters/slideMaster1.xml".to_string(),
        ]
    );
    assert_eq!(score_number(4.0, 4.0), 1.0);
    assert_eq!(score_number(4.0, 3.0), 0.75);
    assert_eq!(score_number(0.0, 5.0), 0.0);
    assert_eq!(score_number(0.0, 0.0), 1.0);
    assert_eq!(score_text("same words", "same words"), 1.0);
    assert!((score_text("a b", "a c") - 1.0 / 3.0).abs() < 1e-9);
    assert_eq!(score_text("", ""), 1.0);

    let mut before_counts = BTreeMap::new();
    before_counts.insert("paragraphs".to_string(), 4);
    before_counts.insert("bold".to_string(), 1);
    before_counts.insert("italic".to_string(), 1);
    let before = FeatureVector {
        counts: before_counts,
        text: "Quarterly Report Revenue".to_string(),
        parts: Vec::new(),
    };
    let mut after_counts = BTreeMap::new();
    after_counts.insert("paragraphs".to_string(), 4);
    after_counts.insert("bold".to_string(), 1);
    after_counts.insert("italic".to_string(), 0);
    after_counts.insert("underline".to_string(), 2);
    let after = FeatureVector {
        counts: after_counts,
        text: "Quarterly Report Costs".to_string(),
        parts: Vec::new(),
    };
    let result = score_vectors(&before, &after, "docx");
    assert_eq!(result.rows.len(), DOCX_FEATURES.len());
    let status_of = |feature: &str| -> String {
        for row in &result.rows {
            if row.feature == feature {
                return row.status.clone();
            }
        }
        String::new()
    };
    assert_eq!(status_of("text"), "changed");
    assert_eq!(status_of("bold"), "kept");
    assert_eq!(status_of("italic"), "dropped");
    assert_eq!(status_of("underline"), "added");
    for row in &result.rows {
        if row.feature == "text" {
            assert_eq!(row.before, ScoreValue::Text("Quarterly Report Revenue".to_string()));
            assert_eq!(row.after, ScoreValue::Text("Quarterly Report Costs".to_string()));
        }
        if row.feature == "italic" {
            assert_eq!(row.before, ScoreValue::Number(1));
            assert_eq!(row.after, ScoreValue::Number(0));
        }
    }
    assert!(result.overall > 0.0 && result.overall < 1.0);
}

#[test]
fn features_vector_rejects_unknown_kind() {
    let archive = Archive {
        files: BTreeMap::new(),
        names: Vec::new(),
        entries: 0,
        central_offset: 0,
        local_scan: false,
    };
    assert_eq!(
        feature_vector("pdf", &archive),
        Err("unknown-kind:pdf".to_string())
    );
}
