use std::collections::{BTreeMap, BTreeSet};

use super::office_zip::{count_attr, count_tag, read_xml, text_of, Archive};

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

const DOCX_PART_PATTERNS: &[&str] = &[
    "word/document.xml",
    "word/footnotes.xml",
    "word/comments.xml",
    "word/charts/chart",
];
const PPTX_PART_PATTERNS: &[&str] = &[
    "ppt/slides/slide",
    "ppt/slideMasters/",
    "ppt/notesSlides/",
    "ppt/charts/chart",
];
const XLSX_PART_PATTERNS: &[&str] = &[
    "xl/workbook.xml",
    "xl/worksheets/sheet",
    "xl/sharedStrings.xml",
    "xl/tables/",
    "xl/comments",
    "xl/styles.xml",
];

#[derive(Clone, Debug, PartialEq)]
pub struct FeatureVector {
    pub counts: BTreeMap<String, usize>,
    pub text: String,
    pub parts: Vec<String>,
}

impl FeatureVector {
    pub fn count(&self, tag: &str) -> usize {
        match self.counts.get(tag) {
            Some(value) => *value,
            None => 0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ScoreRow {
    pub feature: String,
    pub status: String,
    pub score: f64,
}

#[derive(Clone, Debug)]
pub struct Score {
    pub overall: f64,
    pub rows: Vec<ScoreRow>,
}

pub fn matching_parts(names: &[String], kind: &str) -> Vec<String> {
    let patterns: &[&str] = match kind {
        "docx" => DOCX_PART_PATTERNS,
        "pptx" => PPTX_PART_PATTERNS,
        "xlsx" => XLSX_PART_PATTERNS,
        _ => &[],
    };
    let mut out: Vec<String> = names
        .iter()
        .filter(|name| patterns.iter().any(|&pattern| name.as_str().starts_with(pattern)))
        .cloned()
        .collect();
    out.sort();
    out
}

fn count_across(xml_parts: &[String], local: &str) -> usize {
    let mut total = 0usize;
    for xml in xml_parts {
        total += count_tag(xml, local);
    }
    total
}

fn count_attr_across(xml_parts: &[String], attr: &str, value: &str) -> usize {
    let mut total = 0usize;
    for xml in xml_parts {
        total += count_attr(xml, attr, value);
    }
    total
}

pub fn feature_vector(kind: &str, archive: &Archive) -> Result<FeatureVector, String> {
    let features: &[&str] = match kind {
        "docx" => DOCX_FEATURES,
        "pptx" => PPTX_FEATURES,
        "xlsx" => XLSX_FEATURES,
        other => return Err(format!("unknown-kind:{other}")),
    };
    let names = matching_parts(&archive.names, kind);
    let mut xml_parts: Vec<String> = Vec::new();
    for name in &names {
        if let Some(xml) = read_xml(&archive.files, name) {
            if !xml.is_empty() {
                xml_parts.push(xml);
            }
        }
    }
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for name in features {
        counts.insert(name.to_string(), 0);
    }
    let set = |counts: &mut BTreeMap<String, usize>, key: &str, value: usize| {
        counts.insert(key.to_string(), value);
    };
    match kind {
        "docx" => {
            set(&mut counts, "paragraphs", count_across(&xml_parts, "p"));
            set(&mut counts, "tables", count_across(&xml_parts, "tbl"));
            set(&mut counts, "bold", count_across(&xml_parts, "b"));
            set(&mut counts, "italic", count_across(&xml_parts, "i"));
            set(&mut counts, "underline", count_across(&xml_parts, "u"));
            set(
                &mut counts,
                "hyperlinks",
                count_across(&xml_parts, "hyperlink"),
            );
            set(
                &mut counts,
                "images",
                count_across(&xml_parts, "drawing") + count_across(&xml_parts, "pict"),
            );
            set(&mut counts, "charts", count_across(&xml_parts, "chart"));
            set(
                &mut counts,
                "footnotes",
                count_across(&xml_parts, "footnote"),
            );
            set(
                &mut counts,
                "tracked_changes",
                count_across(&xml_parts, "ins") + count_across(&xml_parts, "del"),
            );
            set(
                &mut counts,
                "comments",
                count_across(&xml_parts, "comment"),
            );
            set(&mut counts, "numbering", count_across(&xml_parts, "numPr"));
        }
        "pptx" => {
            let slides = names
                .iter()
                .filter(|name| name.starts_with("ppt/slides/slide"))
                .count();
            let masters = names
                .iter()
                .filter(|name| name.starts_with("ppt/slideMasters/"))
                .count();
            set(&mut counts, "slides", slides);
            set(&mut counts, "shapes", count_across(&xml_parts, "sp"));
            set(&mut counts, "tables", count_across(&xml_parts, "tbl"));
            set(
                &mut counts,
                "bold",
                count_attr_across(&xml_parts, "b", "1"),
            );
            set(
                &mut counts,
                "italic",
                count_attr_across(&xml_parts, "i", "1"),
            );
            set(
                &mut counts,
                "underline",
                count_attr_across(&xml_parts, "u", "sng"),
            );
            set(&mut counts, "images", count_across(&xml_parts, "pic"));
            set(&mut counts, "charts", count_across(&xml_parts, "chart"));
            set(&mut counts, "masters", masters);
        }
        "xlsx" => {
            set(&mut counts, "sheets", count_across(&xml_parts, "sheet"));
            set(&mut counts, "rows", count_across(&xml_parts, "row"));
            set(&mut counts, "cells", count_across(&xml_parts, "c"));
            set(&mut counts, "formulas", count_across(&xml_parts, "f"));
            set(
                &mut counts,
                "shared_strings",
                count_across(&xml_parts, "si"),
            );
            set(&mut counts, "tables", count_across(&xml_parts, "table"));
            set(&mut counts, "bold", count_across(&xml_parts, "b"));
            set(&mut counts, "italic", count_across(&xml_parts, "i"));
            set(&mut counts, "underline", count_across(&xml_parts, "u"));
            set(
                &mut counts,
                "comments",
                count_across(&xml_parts, "comment"),
            );
        }
        _ => {}
    }
    let text = text_of(&xml_parts);
    Ok(FeatureVector {
        counts,
        text,
        parts: names,
    })
}

pub fn score_number(before: usize, after: usize) -> f64 {
    if before == after {
        return 1.0;
    }
    let ceiling = before.max(after);
    if ceiling == 0 {
        return 1.0;
    }
    1.0 - ((after as f64 - before as f64).abs() / ceiling as f64)
}

pub fn score_text(before: &str, after: &str) -> f64 {
    if before == after {
        return 1.0;
    }
    let words_a: Vec<String> = before
        .to_lowercase()
        .split_whitespace()
        .filter(|word| !word.is_empty())
        .map(|word| word.to_string())
        .collect();
    let words_b: Vec<String> = after
        .to_lowercase()
        .split_whitespace()
        .filter(|word| !word.is_empty())
        .map(|word| word.to_string())
        .collect();
    if words_a.is_empty() && words_b.is_empty() {
        return 1.0;
    }
    let set_b: BTreeSet<String> = words_b.iter().cloned().collect();
    let mut hits = 0usize;
    for word in &words_a {
        if set_b.contains(word) {
            hits += 1;
        }
    }
    let union = words_a.len() + words_b.len() - hits;
    if union == 0 {
        0.0
    } else {
        hits as f64 / union as f64
    }
}

pub fn score_vectors(before: &FeatureVector, after: &FeatureVector, kind: &str) -> Score {
    let features: &[&str] = match kind {
        "docx" => DOCX_FEATURES,
        "pptx" => PPTX_FEATURES,
        "xlsx" => XLSX_FEATURES,
        _ => &[],
    };
    let mut rows: Vec<ScoreRow> = Vec::new();
    let mut total = 0.0f64;
    for name in features {
        let (score, status) = if *name == "text" {
            let value = score_text(&before.text, &after.text);
            let label = if value == 1.0 { "kept" } else { "changed" };
            (value, label.to_string())
        } else {
            let a = before.count(name);
            let b = after.count(name);
            let value = score_number(a, b);
            let label = if value == 1.0 {
                "kept".to_string()
            } else if b < a {
                "dropped".to_string()
            } else {
                "added".to_string()
            };
            (value, label)
        };
        rows.push(ScoreRow {
            feature: (*name).to_string(),
            status,
            score,
        });
        total += score;
    }
    let overall = if rows.is_empty() {
        0.0
    } else {
        total / rows.len() as f64
    };
    Score { overall, rows }
}
