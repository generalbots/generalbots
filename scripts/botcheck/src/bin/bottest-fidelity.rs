//! Rust port of bottest/tools/fidelity/{fidelity.py,fx_compare.py,
//! fx_extract.py,fx_fixtures.py,fx_report.py} (#2457).

#[path = "bottest_support/mod.rs"]
mod support;
#[path = "bottest_fidelity/mod.rs"]
mod office_fidelity;

use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use support::{
    count_local, fnmatchcase, gather_text, gather_text_refs, json_pretty, map_insert,
    number_from_f64, number_from_i64, parse_xml, python_repr_str, python_str_value,
    round_places, sha256_hex, unique_temp_dir, zip_entries, zip_read_entry, zip_stored,
    XmlElement, XmlParts, ZipBuildEntry,
};

const MAX_DIFF_CHARS: usize = 4000;
const DEFAULT_THRESHOLD: f64 = 0.95;
const DEFAULT_TEXT_WEIGHT: f64 = 3.0;
const SCHEMA_VERSION: i64 = 1;
const ISSUE: i64 = 2457;
const KINDS: [&str; 3] = ["docx", "pptx", "xlsx"];
const SELF_TEST_DIR: &str = "/tmp/opencode";
const SELF_TEST_THRESHOLD: f64 = 0.95;
const SELF_TEST_TEXT_WEIGHT: f64 = 3.0;

const DOCX_FEATURES: [(&str, &str); 13] = [
    ("paragraphs", "count"),
    ("tables", "count"),
    ("text", "text"),
    ("bold", "count"),
    ("italic", "count"),
    ("underline", "count"),
    ("hyperlinks", "count"),
    ("images", "count"),
    ("charts", "count"),
    ("footnotes", "count"),
    ("tracked_changes", "count"),
    ("comments", "count"),
    ("numbering", "count"),
];
const PPTX_FEATURES: [(&str, &str); 10] = [
    ("slides", "count"),
    ("shapes", "count"),
    ("tables", "count"),
    ("text", "text"),
    ("bold", "count"),
    ("italic", "count"),
    ("underline", "count"),
    ("images", "count"),
    ("charts", "count"),
    ("masters", "count"),
];
const XLSX_FEATURES: [(&str, &str); 11] = [
    ("sheets", "count"),
    ("rows", "count"),
    ("cells", "count"),
    ("formulas", "count"),
    ("shared_strings", "count"),
    ("tables", "count"),
    ("text", "text"),
    ("bold", "count"),
    ("italic", "count"),
    ("underline", "count"),
    ("comments", "count"),
];

fn features_for(kind: &str) -> &'static [(&'static str, &'static str)] {
    match kind {
        "docx" => &DOCX_FEATURES,
        "pptx" => &PPTX_FEATURES,
        "xlsx" => &XLSX_FEATURES,
        _ => &[],
    }
}

fn kind_for(path: &Path) -> String {
    match path.extension() {
        Some(ext) => {
            let lower = ext.to_string_lossy().to_lowercase();
            if KINDS.contains(&lower.as_str()) {
                lower
            } else {
                String::new()
            }
        }
        None => String::new(),
    }
}

fn part_patterns(kind: &str) -> &'static [&'static str] {
    match kind {
        "docx" => &[
            "word/document.xml",
            "word/footnotes.xml",
            "word/comments.xml",
            "word/charts/chart*.xml",
        ],
        "pptx" => &[
            "ppt/slides/slide*.xml",
            "ppt/slideMasters/*.xml",
            "ppt/notesSlides/*.xml",
            "ppt/charts/chart*.xml",
        ],
        "xlsx" => &[
            "xl/workbook.xml",
            "xl/worksheets/sheet*.xml",
            "xl/sharedStrings.xml",
            "xl/tables/*.xml",
            "xl/comments*.xml",
            "xl/styles.xml",
        ],
        _ => &[],
    }
}

fn load_parts(path: &Path, kind: &str) -> Result<XmlParts, String> {
    if !KINDS.contains(&kind) {
        return Err("unknown-kind".to_string());
    }
    let data = fs::read(path).map_err(|_| "io-error".to_string())?;
    let entries = match zip_entries(&data) {
        Ok(e) => e,
        Err(_) => return Err("not-a-zip".to_string()),
    };
    let patterns = part_patterns(kind);
    let mut selected: BTreeSet<String> = BTreeSet::new();
    for e in &entries {
        if patterns.iter().any(|p| fnmatchcase(&e.name, p)) {
            selected.insert(e.name.clone());
        }
    }
    let mut parts = XmlParts::new();
    for name in selected {
        let entry = match entries.iter().find(|e| e.name == name) {
            Some(e) => e,
            None => continue,
        };
        let bytes = match zip_read_entry(&data, entry) {
            Ok(b) => b,
            Err(_) => return Err("not-a-zip".to_string()),
        };
        let root = match parse_xml(&bytes) {
            Ok(r) => r,
            Err(_) => return Err(format!("bad-xml:{}", name)),
        };
        parts.insert(name, root);
    }
    Ok(parts)
}

#[derive(Debug, Clone)]
enum FeatureVal {
    Count(i64),
    Text(String),
}

type FeatureVec = BTreeMap<String, FeatureVal>;

fn fv_count(map: &mut FeatureVec, key: &str, v: usize) {
    map.insert(key.to_string(), FeatureVal::Count(v as i64));
}

fn fv_text(map: &mut FeatureVec, key: &str, v: String) {
    map.insert(key.to_string(), FeatureVal::Text(v));
}

fn count_attr_value_roots(roots: &[&XmlElement], attr: &str, value: &str) -> usize {
    let mut total = 0usize;
    for root in roots {
        for el in root.iter() {
            if el.attrs.iter().any(|(k, v)| k.as_str() == attr && v.as_str() == value) {
                total += 1;
            }
        }
    }
    total
}

fn count_attr_truthy_roots(roots: &[&XmlElement], attr: &str) -> usize {
    let falsey = ["", "0", "none", "false", "off"];
    let mut total = 0usize;
    for root in roots {
        for el in root.iter() {
            if el.attrs.iter().any(|(k, v)| {
                if k.as_str() != attr {
                    return false;
                }
                let lower = v.trim().to_lowercase();
                !falsey.contains(&lower.as_str())
            }) {
                total += 1;
            }
        }
    }
    total
}

fn extract(path: &Path, kind: &str) -> Result<FeatureVec, String> {
    let parts = load_parts(path, kind)?;
    let mut out = FeatureVec::new();
    match kind {
        "docx" => {
            let document = match parts.get("word/document.xml") {
                Some(d) => d,
                None => return Err("missing-part:word/document.xml".to_string()),
            };
            let charts: Vec<&XmlElement> = parts
                .iter()
                .filter(|(n, _)| n.contains("/charts/"))
                .map(|(_, r)| r)
                .collect();
            fv_count(&mut out, "paragraphs", count_local(Some(document), "p"));
            fv_count(&mut out, "tables", count_local(Some(document), "tbl"));
            fv_text(&mut out, "text", gather_text(&parts, &["t"]));
            fv_count(&mut out, "bold", count_local(Some(document), "b"));
            fv_count(&mut out, "italic", count_local(Some(document), "i"));
            fv_count(&mut out, "underline", count_local(Some(document), "u"));
            fv_count(
                &mut out,
                "hyperlinks",
                count_local(Some(document), "hyperlink"),
            );
            fv_count(&mut out, "images", count_local(Some(document), "drawing"));
            let chart_count: usize = charts
                .iter()
                .map(|r| count_local(Some(*r), "chart"))
                .sum();
            fv_count(&mut out, "charts", chart_count);
            fv_count(
                &mut out,
                "footnotes",
                count_local(Some(document), "footnoteReference"),
            );
            fv_count(
                &mut out,
                "tracked_changes",
                count_local(Some(document), "ins") + count_local(Some(document), "del"),
            );
            fv_count(
                &mut out,
                "comments",
                count_local(Some(document), "commentReference"),
            );
            fv_count(&mut out, "numbering", count_local(Some(document), "numPr"));
        }
        "pptx" => {
            let slides: Vec<&XmlElement> = parts
                .iter()
                .filter(|(n, _)| fnmatchcase(n, "ppt/slides/slide*.xml"))
                .map(|(_, r)| r)
                .collect();
            let masters_count = parts
                .iter()
                .filter(|(n, _)| n.contains("/slideMasters/"))
                .count();
            let charts: Vec<&XmlElement> = parts
                .iter()
                .filter(|(n, _)| n.contains("/charts/"))
                .map(|(_, r)| r)
                .collect();
            fv_count(&mut out, "slides", slides.len());
            let shapes: usize = slides
                .iter()
                .map(|r| count_local(Some(*r), "sp"))
                .sum();
            fv_count(&mut out, "shapes", shapes);
            let tables: usize = slides
                .iter()
                .map(|r| count_local(Some(*r), "tbl"))
                .sum();
            fv_count(&mut out, "tables", tables);
            fv_text(&mut out, "text", gather_text_refs(slides.iter().copied(), &["t"]));
            fv_count(
                &mut out,
                "bold",
                count_attr_value_roots(&slides, "b", "1"),
            );
            fv_count(
                &mut out,
                "italic",
                count_attr_value_roots(&slides, "i", "1"),
            );
            fv_count(
                &mut out,
                "underline",
                count_attr_truthy_roots(&slides, "u"),
            );
            let images: usize = slides
                .iter()
                .map(|r| count_local(Some(*r), "pic"))
                .sum();
            fv_count(&mut out, "images", images);
            let charts_n: usize = charts
                .iter()
                .map(|r| count_local(Some(*r), "chart"))
                .sum();
            fv_count(&mut out, "charts", charts_n);
            fv_count(&mut out, "masters", masters_count);
        }
        "xlsx" => {
            let workbook = parts.get("xl/workbook.xml");
            let worksheets: Vec<&XmlElement> = parts
                .iter()
                .filter(|(n, _)| n.contains("/worksheets/"))
                .map(|(_, r)| r)
                .collect();
            let tables: Vec<&XmlElement> = parts
                .iter()
                .filter(|(n, _)| n.contains("/tables/"))
                .map(|(_, r)| r)
                .collect();
            let comments: Vec<&XmlElement> = parts
                .iter()
                .filter(|(n, _)| fnmatchcase(n, "xl/comments*.xml"))
                .map(|(_, r)| r)
                .collect();
            let styles = parts.get("xl/styles.xml");
            let shared = parts.get("xl/sharedStrings.xml");
            let mut text_parts: Vec<&XmlElement> = Vec::new();
            for r in &worksheets {
                text_parts.push(*r);
            }
            if let Some(s) = shared {
                text_parts.push(s);
            }
            for r in &comments {
                text_parts.push(*r);
            }
            fv_count(&mut out, "sheets", count_local(workbook, "sheet"));
            let rows: usize = worksheets
                .iter()
                .map(|r| count_local(Some(*r), "row"))
                .sum();
            fv_count(&mut out, "rows", rows);
            let cells: usize = worksheets
                .iter()
                .map(|r| count_local(Some(*r), "c"))
                .sum();
            fv_count(&mut out, "cells", cells);
            let formulas: usize = worksheets
                .iter()
                .map(|r| count_local(Some(*r), "f"))
                .sum();
            fv_count(&mut out, "formulas", formulas);
            fv_count(
                &mut out,
                "shared_strings",
                count_local(shared, "si"),
            );
            let tables_n: usize = tables
                .iter()
                .map(|r| count_local(Some(*r), "table"))
                .sum();
            fv_count(&mut out, "tables", tables_n);
            fv_text(
                &mut out,
                "text",
                gather_text_refs(text_parts.iter().copied(), &["t", "v"]),
            );
            fv_count(&mut out, "bold", count_local(styles, "b"));
            fv_count(&mut out, "italic", count_local(styles, "i"));
            fv_count(&mut out, "underline", count_local(styles, "u"));
            let comments_n: usize = comments
                .iter()
                .map(|r| count_local(Some(*r), "comment"))
                .sum();
            fv_count(&mut out, "comments", comments_n);
        }
        _ => return Err("unknown-kind".to_string()),
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Comparison
// ---------------------------------------------------------------------------

fn discover(root: &Path) -> BTreeMap<String, PathBuf> {
    let mut found = BTreeMap::new();
    if !root.is_dir() {
        return found;
    }
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let rd = match fs::read_dir(&dir) {
            Ok(r) => r,
            Err(_) => continue,
        };
        for item in rd {
            let entry = match item {
                Ok(e) => e,
                Err(_) => continue,
            };
            let path = entry.path();
            let meta = match fs::metadata(&path) {
                Ok(m) => m,
                Err(_) => continue,
            };
            if meta.is_dir() {
                stack.push(path);
            } else if meta.is_file() && !kind_for(&path).is_empty() {
                if let Ok(rel) = path.strip_prefix(root) {
                    let mut parts: Vec<String> = Vec::new();
                    for comp in rel.components() {
                        parts.push(comp.as_os_str().to_string_lossy().into_owned());
                    }
                    found.insert(parts.join("/"), path);
                }
            }
        }
    }
    found
}

fn count_score(original: i64, roundtrip: i64) -> (f64, &'static str) {
    if original == roundtrip {
        return (1.0, "match");
    }
    let denom = original.max(roundtrip) as f64;
    let score = if denom == 0.0 {
        1.0
    } else {
        1.0 - (original - roundtrip).abs() as f64 / denom
    };
    let clamped = score.max(0.0).min(1.0);
    let status = if roundtrip < original {
        "dropped"
    } else {
        "added"
    };
    (round_places(clamped, 6), status)
}

fn find_longest_match(
    a: &[char],
    b: &[char],
    b2j: &BTreeMap<char, Vec<usize>>,
    alo: usize,
    ahi: usize,
    blo: usize,
    bhi: usize,
) -> (usize, usize, usize) {
    let mut besti = alo;
    let mut bestj = blo;
    let mut bestsize = 0usize;
    for i in alo..ahi {
        if let Some(positions) = b2j.get(&a[i]) {
            for &j in positions {
                if j < blo {
                    continue;
                }
                if j >= bhi {
                    break;
                }
                let mut k = 1usize;
                while i + k < ahi && j + k < bhi && a[i + k] == b[j + k] {
                    k += 1;
                }
                if k > bestsize {
                    besti = i;
                    bestj = j;
                    bestsize = k;
                }
            }
        }
    }
    (besti, bestj, bestsize)
}

fn sequence_ratio(a: &str, b: &str) -> f64 {
    let ac: Vec<char> = a.chars().take(MAX_DIFF_CHARS).collect();
    let bc: Vec<char> = b.chars().take(MAX_DIFF_CHARS).collect();
    let total = ac.len() + bc.len();
    if total == 0 {
        return 1.0;
    }
    let mut b2j: BTreeMap<char, Vec<usize>> = BTreeMap::new();
    for (j, c) in bc.iter().enumerate() {
        b2j.entry(*c).or_insert_with(Vec::new).push(j);
    }
    let mut queue: Vec<(usize, usize, usize, usize)> = vec![(0, ac.len(), 0, bc.len())];
    let mut matching: Vec<(usize, usize, usize)> = Vec::new();
    while let Some((alo, ahi, blo, bhi)) = queue.pop() {
        let (i, j, k) = find_longest_match(&ac, &bc, &b2j, alo, ahi, blo, bhi);
        if k > 0 {
            matching.push((i, j, k));
            if alo < i && blo < j {
                queue.push((alo, i, blo, j));
            }
            if i + k < ahi && j + k < bhi {
                queue.push((i + k, ahi, j + k, bhi));
            }
        }
    }
    matching.sort();
    let mut non_adjacent: Vec<(usize, usize, usize)> = Vec::new();
    let mut i1 = 0usize;
    let mut j1 = 0usize;
    let mut k1 = 0usize;
    for (i2, j2, k2) in matching {
        if i1 + k1 == i2 && j1 + k1 == j2 {
            k1 += k2;
        } else {
            if k1 > 0 {
                non_adjacent.push((i1, j1, k1));
            }
            i1 = i2;
            j1 = j2;
            k1 = k2;
        }
    }
    if k1 > 0 {
        non_adjacent.push((i1, j1, k1));
    }
    let matches: usize = non_adjacent.iter().map(|b| b.2).sum();
    2.0 * matches as f64 / total as f64
}

fn text_score(original: &str, roundtrip: &str) -> (f64, &'static str, Map<String, Value>) {
    let mut meta = Map::new();
    map_insert(
        &mut meta,
        "original_len",
        number_from_i64(original.chars().count() as i64),
    );
    map_insert(
        &mut meta,
        "roundtrip_len",
        number_from_i64(roundtrip.chars().count() as i64),
    );
    map_insert(
        &mut meta,
        "original_sha256",
        Value::String(sha256_hex(original.as_bytes())),
    );
    map_insert(
        &mut meta,
        "roundtrip_sha256",
        Value::String(sha256_hex(roundtrip.as_bytes())),
    );
    if original == roundtrip {
        return (1.0, "match", meta);
    }
    let score = sequence_ratio(original, roundtrip);
    (round_places(score, 6), "degraded", meta)
}

fn shell(
    path: &str,
    kind: &str,
    status: &str,
    score: f64,
    passed: bool,
    features: Option<Vec<Value>>,
    error: &str,
) -> Value {
    let mut map = Map::new();
    map_insert(&mut map, "path", Value::String(path.to_string()));
    map_insert(&mut map, "kind", Value::String(kind.to_string()));
    map_insert(&mut map, "status", Value::String(status.to_string()));
    map_insert(&mut map, "score", number_from_f64(score));
    map_insert(&mut map, "passed", Value::Bool(passed));
    if let Some(f) = features {
        map_insert(&mut map, "features", Value::Array(f));
    }
    if !error.is_empty() {
        map_insert(&mut map, "error", Value::String(error.to_string()));
    }
    Value::Object(map)
}

fn compare_pair(
    relpath: &str,
    original: &Path,
    roundtrip: &Path,
    kind: &str,
    threshold: f64,
    text_weight: f64,
) -> Value {
    let before = match extract(original, kind) {
        Ok(v) => v,
        Err(code) => {
            return shell(
                relpath,
                kind,
                "unreadable-original",
                0.0,
                false,
                None,
                &code,
            )
        }
    };
    let after = match extract(roundtrip, kind) {
        Ok(v) => v,
        Err(code) => {
            return shell(
                relpath,
                kind,
                "unreadable-roundtrip",
                0.0,
                false,
                None,
                &code,
            )
        }
    };
    let semantic = match office_fidelity::compare_files(original, roundtrip) {
        Ok(c) => c,
        Err(err) => {
            let status = if err.starts_with("original:") {
                "unreadable-original"
            } else if err.starts_with("roundtrip:") {
                "unreadable-roundtrip"
            } else {
                "invalid-package"
            };
            let mut entry = shell(relpath, kind, status, 0.0, false, None, &err);
            if let Some(map) = entry.as_object_mut() {
                map.insert("semantic_ok".to_string(), Value::Bool(false));
                map.insert("deltas".to_string(), Value::Array(Vec::new()));
            }
            return entry;
        }
    };
    let semantic_ok = semantic.passed();
    let mut features: Vec<Value> = Vec::new();
    let mut weighted = 0.0f64;
    let mut total_weight = 0.0f64;
    for (name, ftype) in features_for(kind) {
        let weight = if *ftype == "text" { text_weight } else { 1.0 };
        let feature = if *ftype == "text" {
            let btext = match before.get(*name) {
                Some(FeatureVal::Text(t)) => String::clone(t),
                _ => String::new(),
            };
            let atext = match after.get(*name) {
                Some(FeatureVal::Text(t)) => String::clone(t),
                _ => String::new(),
            };
            let (score, status, meta) = text_score(&btext, &atext);
            let mut fm = Map::new();
            map_insert(&mut fm, "name", Value::String((*name).to_string()));
            map_insert(&mut fm, "type", Value::String("text".to_string()));
            map_insert(&mut fm, "score", number_from_f64(score));
            map_insert(&mut fm, "status", Value::String(status.to_string()));
            for (k, v) in meta {
                fm.insert(k, v);
            }
            weighted += score * weight;
            total_weight += weight;
            Value::Object(fm)
        } else {
            let bv = match before.get(*name) {
                Some(FeatureVal::Count(c)) => *c,
                _ => 0,
            };
            let av = match after.get(*name) {
                Some(FeatureVal::Count(c)) => *c,
                _ => 0,
            };
            let (score, status) = count_score(bv, av);
            let mut fm = Map::new();
            map_insert(&mut fm, "name", Value::String((*name).to_string()));
            map_insert(&mut fm, "type", Value::String("count".to_string()));
            map_insert(&mut fm, "original", number_from_i64(bv));
            map_insert(&mut fm, "roundtrip", number_from_i64(av));
            map_insert(&mut fm, "score", number_from_f64(score));
            map_insert(&mut fm, "status", Value::String(status.to_string()));
            weighted += score * weight;
            total_weight += weight;
            Value::Object(fm)
        };
        features.push(feature);
    }
    let semantic_score = if semantic_ok { 1.0 } else { 0.0 };
    weighted += semantic_score;
    total_weight += 1.0;
    let mut semantic_feature = Map::new();
    map_insert(
        &mut semantic_feature,
        "name",
        Value::String("semantic_contract".to_string()),
    );
    map_insert(
        &mut semantic_feature,
        "type",
        Value::String("semantic".to_string()),
    );
    map_insert(
        &mut semantic_feature,
        "score",
        number_from_f64(semantic_score),
    );
    map_insert(
        &mut semantic_feature,
        "status",
        Value::String(if semantic_ok { "match" } else { "failed" }.to_string()),
    );
    features.push(Value::Object(semantic_feature));
    let score = if total_weight > 0.0 {
        round_places(weighted / total_weight, 6)
    } else {
        0.0
    };
    let passed = score >= threshold && semantic_ok;
    let mut entry = shell(
        relpath,
        kind,
        "matched",
        score,
        passed,
        Some(features),
        "",
    );
    if let Some(map) = entry.as_object_mut() {
        map.insert("semantic_ok".to_string(), Value::Bool(semantic_ok));
        map.insert(
            "deltas".to_string(),
            Value::Array(semantic.deltas.iter().map(|d| d.to_value()).collect()),
        );
        map.insert(
            "object_digests".to_string(),
            semantic.object_digests_json(),
        );
        map.insert(
            "relationship_edges".to_string(),
            semantic.relationship_edges_json(),
        );
        map.insert(
            "relationship_diff".to_string(),
            semantic.relationship_diff_json(),
        );
    }
    entry
}

fn build_report(
    original: &Path,
    roundtrip: &Path,
    threshold: f64,
    text_weight: f64,
) -> Value {
    let before = discover(original);
    let after = discover(roundtrip);
    let mut keys: BTreeSet<String> = BTreeSet::new();
    for k in before.keys() {
        keys.insert(k.clone());
    }
    for k in after.keys() {
        keys.insert(k.clone());
    }
    let mut entries: Vec<Value> = Vec::new();
    for relpath in keys {
        let kind = kind_for(Path::new(&relpath));
        match (before.get(&relpath), after.get(&relpath)) {
            (Some(b), Some(a)) => entries.push(compare_pair(
                &relpath,
                b,
                a,
                &kind,
                threshold,
                text_weight,
            )),
            (Some(_), None) => {
                entries.push(shell(&relpath, &kind, "missing", 0.0, false, None, ""))
            }
            (None, Some(_)) => {
                entries.push(shell(&relpath, &kind, "extra", 0.0, false, None, ""))
            }
            (None, None) => {}
        }
    }
    let total = entries.len();
    let mut sum_scores = 0.0f64;
    let mut matched = 0i64;
    let mut missing = 0i64;
    let mut extra = 0i64;
    let mut unreadable = 0i64;
    let mut passed_files = 0i64;
    let mut failed_files = 0i64;
    let mut semantic_failures = 0i64;
    for e in &entries {
        let status = e
            .get("status")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let passed = e
            .get("passed")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let score = e.get("score").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let semantic_ok = if status == "matched" {
            e.get("semantic_ok")
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
        } else {
            false
        };
        if !semantic_ok {
            semantic_failures += 1;
        }
        sum_scores += score;
        if status == "matched" {
            matched += 1;
        } else if status == "missing" {
            missing += 1;
        } else if status == "extra" {
            extra += 1;
        }
        if status.starts_with("unreadable") {
            unreadable += 1;
        }
        if passed {
            passed_files += 1;
        } else {
            failed_files += 1;
        }
    }
    let (overall, note) = if total == 0 {
        (0.0, "no-office-files")
    } else {
        (round_places(sum_scores / total as f64, 6), "")
    };
    let mut summary = Map::new();
    map_insert(&mut summary, "files_total", number_from_i64(total as i64));
    map_insert(&mut summary, "files_matched", number_from_i64(matched));
    map_insert(&mut summary, "files_missing", number_from_i64(missing));
    map_insert(&mut summary, "files_extra", number_from_i64(extra));
    map_insert(
        &mut summary,
        "files_unreadable",
        number_from_i64(unreadable),
    );
    map_insert(
        &mut summary,
        "files_passed",
        number_from_i64(passed_files),
    );
    map_insert(
        &mut summary,
        "files_failed",
        number_from_i64(failed_files),
    );
    map_insert(
        &mut summary,
        "semantic_failures",
        number_from_i64(semantic_failures),
    );
    map_insert(&mut summary, "overall_score", number_from_f64(overall));
    map_insert(
        &mut summary,
        "passed",
        Value::Bool(
            total > 0
                && overall >= threshold
                && failed_files == 0
                && missing == 0
                && extra == 0
                && unreadable == 0
                && semantic_failures == 0,
        ),
    );
    if !note.is_empty() {
        map_insert(&mut summary, "note", Value::String(note.to_string()));
    }
    let mut report = Map::new();
    map_insert(&mut report, "tool", Value::String("fidelity".to_string()));
    map_insert(&mut report, "issue", number_from_i64(ISSUE));
    map_insert(
        &mut report,
        "schema_version",
        number_from_i64(SCHEMA_VERSION),
    );
    map_insert(
        &mut report,
        "original",
        Value::String(original.to_string_lossy().into_owned()),
    );
    map_insert(
        &mut report,
        "roundtrip",
        Value::String(roundtrip.to_string_lossy().into_owned()),
    );
    map_insert(&mut report, "threshold", number_from_f64(threshold));
    map_insert(&mut report, "text_weight", number_from_f64(text_weight));
    map_insert(&mut report, "summary", Value::Object(summary));
    map_insert(&mut report, "files", Value::Array(entries));
    Value::Object(report)
}

fn render_json(report: &Value) -> String {
    let mut s = json_pretty(report);
    s.push('\n');
    s
}

fn fmt6(v: f64) -> String {
    format!("{:.6}", v)
}

fn bool_at(v: &Value, key: &str) -> bool {
    v.get(key).and_then(|x| x.as_bool()).unwrap_or(false)
}
fn i64_at(v: &Value, key: &str) -> i64 {
    v.get(key).and_then(|x| x.as_i64()).unwrap_or(0)
}
fn f64_at(v: &Value, key: &str) -> f64 {
    v.get(key).and_then(|x| x.as_f64()).unwrap_or(0.0)
}
fn str_at<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("")
}

fn render_markdown(report: &Value) -> String {
    let summary = match report.get("summary") {
        Some(v) => v,
        None => return String::new(),
    };
    let verdict = |passed: bool| if passed { "PASS" } else { "FAIL" };
    let mut lines: Vec<String> = Vec::new();
    lines.push("# Office round-trip fidelity report (#2457)".to_string());
    lines.push(String::new());
    lines.push(format!("- Original: `{}`", str_at(report, "original")));
    lines.push(format!("- Round-tripped: `{}`", str_at(report, "roundtrip")));
    lines.push(format!(
        "- Threshold: `{}`",
        fmt6(f64_at(report, "threshold"))
    ));
    let tw = report.get("text_weight").cloned().unwrap_or(Value::Null);
    lines.push(format!("- Text weight: `{}`", python_str_value(&tw)));
    lines.push(String::new());
    lines.push("## Summary".to_string());
    lines.push(String::new());
    lines.push("| Metric | Value |".to_string());
    lines.push("| --- | --- |".to_string());
    lines.push(format!(
        "| Files (union) | {} |",
        i64_at(summary, "files_total")
    ));
    lines.push(format!(
        "| Matched | {} |",
        i64_at(summary, "files_matched")
    ));
    lines.push(format!(
        "| Missing | {} |",
        i64_at(summary, "files_missing")
    ));
    lines.push(format!("| Extra | {} |", i64_at(summary, "files_extra")));
    lines.push(format!(
        "| Unreadable | {} |",
        i64_at(summary, "files_unreadable")
    ));
    lines.push(format!(
        "| Passed files | {} |",
        i64_at(summary, "files_passed")
    ));
    lines.push(format!(
        "| Failed files | {} |",
        i64_at(summary, "files_failed")
    ));
    lines.push(format!(
        "| Overall score | {} |",
        fmt6(f64_at(summary, "overall_score"))
    ));
    lines.push(format!(
        "| **Result** | **{}** |",
        verdict(bool_at(summary, "passed"))
    ));
    if let Some(note) = summary.get("note").and_then(|v| v.as_str()) {
        if !note.is_empty() {
            lines.push(String::new());
            lines.push(format!("Note: `{}`.", note));
        }
    }
    lines.push(String::new());
    lines.push("## Per-file".to_string());
    lines.push(String::new());
    lines.push("| Path | Kind | Status | Score | Result |".to_string());
    lines.push("| --- | --- | --- | ---: | --- |".to_string());
    if let Some(files) = report.get("files").and_then(|v| v.as_array()) {
        for entry in files {
            lines.push(format!(
                "| `{}` | {} | {} | {} | {} |",
                str_at(entry, "path"),
                str_at(entry, "kind"),
                str_at(entry, "status"),
                fmt6(f64_at(entry, "score")),
                verdict(bool_at(entry, "passed"))
            ));
        }
    }
    lines.push(String::new());
    lines.push("## Feature differences".to_string());
    lines.push(String::new());
    lines.push("Only non-matching features and non-matched files are listed.".to_string());
    lines.push(String::new());
    lines.push(
        "| Path | Feature | Type | Original | Round-tripped | Score | Status |".to_string(),
    );
    lines.push("| --- | --- | --- | --- | --- | ---: | --- |".to_string());
    let mut any_diff = false;
    if let Some(files) = report.get("files").and_then(|v| v.as_array()) {
        for entry in files {
            let path = str_at(entry, "path");
            if str_at(entry, "status") != "matched" {
                any_diff = true;
                let detail = entry
                    .get("error")
                    .and_then(|v| v.as_str())
                    .unwrap_or("-");
                lines.push(format!(
                    "| `{}` | - | - | - | - | - | {} ({}) |",
                    path,
                    str_at(entry, "status"),
                    detail
                ));
                continue;
            }
            if let Some(features) = entry.get("features").and_then(|v| v.as_array()) {
                for feature in features {
                    if str_at(feature, "status") == "match" {
                        continue;
                    }
                    any_diff = true;
                    let (original, roundtrip) = if str_at(feature, "type") == "text" {
                        let osha = str_at(feature, "original_sha256");
                        let rsha = str_at(feature, "roundtrip_sha256");
                        let osha12: String = osha.chars().take(12).collect();
                        let rsha12: String = rsha.chars().take(12).collect();
                        (
                            format!(
                                "len={} {}",
                                i64_at(feature, "original_len"),
                                osha12
                            ),
                            format!(
                                "len={} {}",
                                i64_at(feature, "roundtrip_len"),
                                rsha12
                            ),
                        )
                    } else {
                        (
                            python_str_value(
                                feature.get("original").unwrap_or(&Value::Null),
                            ),
                            python_str_value(
                                feature.get("roundtrip").unwrap_or(&Value::Null),
                            ),
                        )
                    };
                    lines.push(format!(
                        "| `{}` | {} | {} | {} | {} | {} | {} |",
                        path,
                        str_at(feature, "name"),
                        str_at(feature, "type"),
                        original,
                        roundtrip,
                        fmt6(f64_at(feature, "score")),
                        str_at(feature, "status")
                    ));
                }
            }
        }
    }
    if !any_diff {
        lines.push("| - | - | - | - | - | - | none |".to_string());
    }
    lines.push(String::new());
    lines.join("\n")
}

// ---------------------------------------------------------------------------
// Synthetic fixtures (#2457)
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct Spec {
    rel: &'static str,
    kind: &'static str,
    vals: Vec<(&'static str, i64)>,
}

fn spec_val(spec: &Spec, key: &str) -> i64 {
    for (k, v) in &spec.vals {
        if *k == key {
            return *v;
        }
    }
    0
}

fn make_spec(rel: &'static str, kind: &'static str, vals: &[(&'static str, i64)]) -> Spec {
    Spec {
        rel,
        kind,
        vals: vals.to_vec(),
    }
}

fn original_specs() -> Vec<Spec> {
    vec![
        make_spec(
            "doc_a.docx",
            "docx",
            &[
                ("paragraphs", 6),
                ("tables", 1),
                ("text_tokens", 12),
                ("bold", 3),
                ("italic", 1),
                ("underline", 0),
                ("hyperlinks", 2),
                ("images", 1),
                ("charts", 1),
                ("footnotes", 1),
                ("tracked_changes", 2),
                ("comments", 1),
                ("numbering", 2),
            ],
        ),
        make_spec(
            "slides_b.pptx",
            "pptx",
            &[
                ("slides", 3),
                ("shapes", 9),
                ("tables", 1),
                ("text_tokens", 15),
                ("bold", 4),
                ("italic", 2),
                ("underline", 1),
                ("images", 2),
                ("charts", 1),
                ("masters", 1),
            ],
        ),
        make_spec(
            "nested/sheet_c.xlsx",
            "xlsx",
            &[
                ("sheets", 2),
                ("rows", 10),
                ("cells", 60),
                ("formulas", 5),
                ("shared_strings", 8),
                ("tables", 1),
                ("text_tokens", 20),
                ("bold", 2),
                ("italic", 0),
                ("underline", 0),
                ("comments", 1),
            ],
        ),
    ]
}

fn clone_spec_with(spec: &Spec, overrides: &[(&'static str, i64)]) -> Spec {
    let mut vals = spec.vals.clone();
    for (ok, ov) in overrides {
        let mut set = false;
        for (k, v) in vals.iter_mut() {
            if k == ok {
                *v = *ov;
                set = true;
                break;
            }
        }
        if !set {
            vals.push((*ok, *ov));
        }
    }
    Spec {
        rel: spec.rel,
        kind: spec.kind,
        vals,
    }
}

fn degraded_specs() -> Vec<Spec> {
    let orig = original_specs();
    let mut out = Vec::new();
    for s in &orig {
        match s.rel {
            "doc_a.docx" => out.push(clone_spec_with(s, &[("charts", 0)])),
            "slides_b.pptx" => out.push(clone_spec_with(s, &[("charts", 0)])),
            "nested/sheet_c.xlsx" => out.push(clone_spec_with(
                s,
                &[("formulas", 0), ("text_tokens", 19)],
            )),
            _ => {}
        }
    }
    out
}

fn extra_specs() -> Vec<Spec> {
    vec![make_spec(
        "orphan.xlsx",
        "xlsx",
        &[
            ("sheets", 1),
            ("rows", 2),
            ("cells", 4),
            ("formulas", 0),
            ("shared_strings", 0),
            ("tables", 0),
            ("text_tokens", 2),
            ("bold", 0),
            ("italic", 0),
            ("underline", 0),
            ("comments", 0),
        ],
    )]
}

fn xml_rep(tag: &str, count: i64) -> String {
    let mut s = String::new();
    for _ in 0..count.max(0) {
        s.push('<');
        s.push_str(tag);
        s.push_str("/>");
    }
    s
}

fn build_docx_fixture(spec: &Spec) -> Vec<ZipBuildEntry> {
    const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    const C_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
    let mut body = String::new();
    body.push_str(&format!(
        "<w:document xmlns:w=\"{}\"><w:body>",
        W_NS
    ));
    body.push_str(&xml_rep("w:p", spec_val(spec, "paragraphs")));
    for i in 0..spec_val(spec, "text_tokens") {
        body.push_str(&format!("<w:t>tok{:04}</w:t>", i));
    }
    body.push_str(&xml_rep("w:tbl", spec_val(spec, "tables")));
    body.push_str(&xml_rep("w:b", spec_val(spec, "bold")));
    body.push_str(&xml_rep("w:i", spec_val(spec, "italic")));
    body.push_str(&xml_rep("w:u", spec_val(spec, "underline")));
    body.push_str(&xml_rep("w:hyperlink", spec_val(spec, "hyperlinks")));
    body.push_str(&xml_rep("w:drawing", spec_val(spec, "images")));
    body.push_str(&xml_rep(
        "w:footnoteReference",
        spec_val(spec, "footnotes"),
    ));
    let tracked = spec_val(spec, "tracked_changes");
    let ins = tracked / 2 + tracked % 2;
    body.push_str(&xml_rep("w:ins", ins));
    body.push_str(&xml_rep("w:del", tracked - ins));
    body.push_str(&xml_rep(
        "w:commentReference",
        spec_val(spec, "comments"),
    ));
    body.push_str(&xml_rep("w:numPr", spec_val(spec, "numbering")));
    body.push_str("</w:body></w:document>");
    let mut entries = vec![
        ZipBuildEntry {
            name: "word/document.xml".to_string(),
            data: body.into_bytes(),
        },
        ZipBuildEntry {
            name: "word/footnotes.xml".to_string(),
            data: format!("<w:footnotes xmlns:w=\"{}\"/>", W_NS).into_bytes(),
        },
        ZipBuildEntry {
            name: "word/comments.xml".to_string(),
            data: format!("<w:comments xmlns:w=\"{}\"/>", W_NS).into_bytes(),
        },
    ];
    for i in 0..spec_val(spec, "charts") {
        entries.push(ZipBuildEntry {
            name: format!("word/charts/chart{}.xml", i + 1),
            data: format!(
                "<c:chartSpace xmlns:c=\"{}\"><c:chart/></c:chartSpace>",
                C_NS
            )
            .into_bytes(),
        });
    }
    entries
}

fn build_pptx_fixture(spec: &Spec) -> Vec<ZipBuildEntry> {
    const P_NS: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
    const A_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
    const C_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
    let mut entries = vec![ZipBuildEntry {
        name: "ppt/presentation.xml".to_string(),
        data: format!("<p:presentation xmlns:p=\"{}\"/>", P_NS).into_bytes(),
    }];
    for i in 0..spec_val(spec, "slides") {
        let mut slide = String::new();
        slide.push_str(&format!(
            "<p:sld xmlns:p=\"{}\" xmlns:a=\"{}\"><p:cSld><p:spTree>",
            P_NS, A_NS
        ));
        if i == 0 {
            slide.push_str(&xml_rep("p:sp", spec_val(spec, "shapes")));
            slide.push_str(&xml_rep("a:tbl", spec_val(spec, "tables")));
            for _ in 0..spec_val(spec, "bold") {
                slide.push_str("<a:rPr b=\"1\"/>");
            }
            for _ in 0..spec_val(spec, "italic") {
                slide.push_str("<a:rPr i=\"1\"/>");
            }
            for _ in 0..spec_val(spec, "underline") {
                slide.push_str("<a:rPr u=\"sng\"/>");
            }
            slide.push_str(&xml_rep("p:pic", spec_val(spec, "images")));
            for j in 0..spec_val(spec, "text_tokens") {
                slide.push_str(&format!("<a:t>ptok{:04}</a:t>", j));
            }
        }
        slide.push_str("</p:spTree></p:cSld></p:sld>");
        entries.push(ZipBuildEntry {
            name: format!("ppt/slides/slide{}.xml", i + 1),
            data: slide.into_bytes(),
        });
    }
    for i in 0..spec_val(spec, "masters") {
        entries.push(ZipBuildEntry {
            name: format!("ppt/slideMasters/slideMaster{}.xml", i + 1),
            data: format!("<p:sldMaster xmlns:p=\"{}\"/>", P_NS).into_bytes(),
        });
    }
    for i in 0..spec_val(spec, "charts") {
        entries.push(ZipBuildEntry {
            name: format!("ppt/charts/chart{}.xml", i + 1),
            data: format!(
                "<c:chartSpace xmlns:c=\"{}\"><c:chart/></c:chartSpace>",
                C_NS
            )
            .into_bytes(),
        });
    }
    entries
}

fn build_xlsx_fixture(spec: &Spec) -> Vec<ZipBuildEntry> {
    const S_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let sheets = xml_rep("sheet", spec_val(spec, "sheets"));
    let mut entries = Vec::new();
    entries.push(ZipBuildEntry {
        name: "xl/workbook.xml".to_string(),
        data: format!(
            "<workbook xmlns=\"{}\"><sheets>{}</sheets></workbook>",
            S_NS, sheets
        )
        .into_bytes(),
    });
    let mut cells = String::new();
    let cells_n = spec_val(spec, "cells");
    let formulas_n = spec_val(spec, "formulas");
    let text_tokens = spec_val(spec, "text_tokens");
    for i in 0..cells_n {
        if i < formulas_n {
            cells.push_str("<c><f>1+1</f></c>");
        } else if i < formulas_n + text_tokens {
            cells.push_str(&format!("<c><v>xtok{:04}</v></c>", i));
        } else {
            cells.push_str("<c/>");
        }
    }
    let worksheet = format!(
        "<worksheet xmlns=\"{}\"><sheetData>{}{}</sheetData></worksheet>",
        S_NS,
        xml_rep("row", spec_val(spec, "rows")),
        cells
    );
    entries.push(ZipBuildEntry {
        name: "xl/worksheets/sheet1.xml".to_string(),
        data: worksheet.into_bytes(),
    });
    let mut shared = String::new();
    for _ in 0..spec_val(spec, "shared_strings") {
        shared.push_str("<si><t>sstok</t></si>");
    }
    entries.push(ZipBuildEntry {
        name: "xl/sharedStrings.xml".to_string(),
        data: format!("<sst xmlns=\"{}\">{}</sst>", S_NS, shared).into_bytes(),
    });
    let mut font = String::new();
    for _ in 0..spec_val(spec, "bold") {
        font.push_str("<font><b/></font>");
    }
    for _ in 0..spec_val(spec, "italic") {
        font.push_str("<font><i/></font>");
    }
    for _ in 0..spec_val(spec, "underline") {
        font.push_str("<font><u/></font>");
    }
    entries.push(ZipBuildEntry {
        name: "xl/styles.xml".to_string(),
        data: format!(
            "<styleSheet xmlns=\"{}\"><fonts>{}</fonts></styleSheet>",
            S_NS, font
        )
        .into_bytes(),
    });
    for i in 0..spec_val(spec, "tables") {
        entries.push(ZipBuildEntry {
            name: format!("xl/tables/table{}.xml", i + 1),
            data: format!("<table xmlns=\"{}\"/>", S_NS).into_bytes(),
        });
    }
    for i in 0..spec_val(spec, "comments") {
        entries.push(ZipBuildEntry {
            name: format!("xl/comments{}.xml", i + 1),
            data: format!(
                "<comments xmlns=\"{}\"><comment>note</comment></comments>",
                S_NS
            )
            .into_bytes(),
        });
    }
    entries
}

fn build_fixture(kind: &str, spec: &Spec) -> Vec<u8> {
    let entries = match kind {
        "docx" => build_docx_fixture(spec),
        "pptx" => build_pptx_fixture(spec),
        "xlsx" => build_xlsx_fixture(spec),
        _ => Vec::new(),
    };
    zip_stored(&entries, 0o644u32 << 16)
}

fn write_corpus(root: &Path, specs: &[Spec]) -> Result<PathBuf, String> {
    for spec in specs {
        let target = root.join(spec.rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let bytes = build_fixture(spec.kind, spec);
        fs::write(&target, bytes).map_err(|e| e.to_string())?;
    }
    Ok(root.to_path_buf())
}

fn check_result(results: &mut Vec<bool>, name: &str, condition: bool, detail: &str) {
    let verdict = if condition { "PASS" } else { "FAIL" };
    if detail.is_empty() {
        println!("[{}] {}", verdict, name);
    } else {
        println!("[{}] {} - {}", verdict, name, detail);
    }
    results.push(condition);
}

fn self_test() -> bool {
    let base = Path::new(SELF_TEST_DIR);
    let root = match unique_temp_dir(base, "fidelity-") {
        Ok(r) => r,
        Err(e) => {
            eprintln!("error: cannot create fixture dir: {}", e);
            return false;
        }
    };
    let orig_specs = original_specs();
    let original = match write_corpus(&root.join("original"), &orig_specs) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("error: {}", e);
            return false;
        }
    };
    let clean = match write_corpus(&root.join("clean"), &orig_specs) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("error: {}", e);
            return false;
        }
    };
    let degraded = match write_corpus(&root.join("degraded"), &degraded_specs()) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("error: {}", e);
            return false;
        }
    };
    if let Err(e) = write_corpus(&degraded, &extra_specs()) {
        eprintln!("error: {}", e);
        return false;
    }
    let missing = match write_corpus(&root.join("missing"), &orig_specs) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("error: {}", e);
            return false;
        }
    };
    let _ = fs::remove_file(missing.join("slides_b.pptx"));

    let mut results: Vec<bool> = Vec::new();
    let doc_spec = orig_specs
        .iter()
        .find(|s| s.rel == "doc_a.docx")
        .cloned();
    let (exp_par, exp_charts) = match doc_spec {
        Some(s) => (spec_val(&s, "paragraphs"), spec_val(&s, "charts")),
        None => (0, 0),
    };
    let extracted = extract(&original.join("doc_a.docx"), "docx");
    let (par, charts) = match extracted {
        Ok(v) => {
            let p = match v.get("paragraphs") {
                Some(FeatureVal::Count(c)) => *c,
                _ => -1,
            };
            let c = match v.get("charts") {
                Some(FeatureVal::Count(x)) => *x,
                _ => -1,
            };
            (p, c)
        }
        Err(_) => (-1, -1),
    };
    check_result(
        &mut results,
        "extract docx counts",
        par == exp_par && charts == exp_charts,
        &format!("paragraphs={} charts={}", par, charts),
    );

    let clean_report = build_report(
        &original,
        &clean,
        SELF_TEST_THRESHOLD,
        SELF_TEST_TEXT_WEIGHT,
    );
    let clean_json = render_json(&clean_report);
    let clean_summary = clean_report.get("summary").cloned().unwrap_or(Value::Null);
    let clean_overall = f64_at(&clean_summary, "overall_score");
    check_result(
        &mut results,
        "identical corpus passes",
        bool_at(&clean_summary, "passed") && clean_overall == 1.0,
        &format!("score={}", python_str_value(&number_from_f64(clean_overall))),
    );

    let again = build_report(
        &original,
        &clean,
        SELF_TEST_THRESHOLD,
        SELF_TEST_TEXT_WEIGHT,
    );
    check_result(
        &mut results,
        "deterministic json",
        clean_json == render_json(&again),
        "",
    );
    check_result(
        &mut results,
        "deterministic markdown",
        render_markdown(&clean_report) == render_markdown(&again),
        "",
    );

    let degraded_report = build_report(
        &original,
        &degraded,
        SELF_TEST_THRESHOLD,
        SELF_TEST_TEXT_WEIGHT,
    );
    let deg_summary = degraded_report
        .get("summary")
        .cloned()
        .unwrap_or(Value::Null);
    let deg_overall = f64_at(&deg_summary, "overall_score");
    check_result(
        &mut results,
        "degraded corpus fails",
        !bool_at(&deg_summary, "passed") && deg_overall < 0.95,
        &format!("score={}", python_str_value(&number_from_f64(deg_overall))),
    );
    let mut statuses: BTreeSet<String> = BTreeSet::new();
    if let Some(files) = degraded_report.get("files").and_then(|v| v.as_array()) {
        for entry in files {
            if let Some(features) = entry.get("features").and_then(|v| v.as_array()) {
                for feature in features {
                    let st = str_at(feature, "status");
                    if !st.is_empty() {
                        statuses.insert(st.to_string());
                    }
                }
            }
        }
    }
    let status_list: Vec<String> = statuses
        .iter()
        .map(|s| python_repr_str(s.as_str()))
        .collect();
    check_result(
        &mut results,
        "dropped chart detected",
        statuses.contains("dropped"),
        &format!("statuses=[{}]", status_list.join(", ")),
    );
    check_result(
        &mut results,
        "extra file detected",
        i64_at(&deg_summary, "files_extra") == 1,
        "",
    );

    let missing_report = build_report(
        &original,
        &missing,
        SELF_TEST_THRESHOLD,
        SELF_TEST_TEXT_WEIGHT,
    );
    let miss_summary = missing_report
        .get("summary")
        .cloned()
        .unwrap_or(Value::Null);
    let any_missing = missing_report
        .get("files")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .any(|e| str_at(e, "status") == "missing")
        })
        .unwrap_or(false);
    check_result(
        &mut results,
        "missing file scored zero",
        i64_at(&miss_summary, "files_missing") == 1 && any_missing,
        "",
    );
    check_result(
        &mut results,
        "markdown verdict",
        render_markdown(&clean_report).contains("PASS")
            && render_markdown(&degraded_report).contains("FAIL"),
        "",
    );
    check_result(
        &mut results,
        "semantic negative and harmless controls",
        office_fidelity::self_test(),
        "",
    );
    println!("fixtures: {}", root.display());
    results.iter().all(|b| *b)
}

// ---------------------------------------------------------------------------
// CLI
// ---------------------------------------------------------------------------

struct Opts {
    original: Option<String>,
    roundtrip: Option<String>,
    threshold: f64,
    text_weight: f64,
    json_path: Option<String>,
    md_path: Option<String>,
    self_test: bool,
}

fn parser_error(message: &str) -> i32 {
    eprintln!("usage: bottest-fidelity [options]");
    eprintln!("error: {}", message);
    2
}

fn parse_args(args: &[String]) -> Result<Opts, i32> {
    let mut opts = Opts {
        original: None,
        roundtrip: None,
        threshold: DEFAULT_THRESHOLD,
        text_weight: DEFAULT_TEXT_WEIGHT,
        json_path: None,
        md_path: None,
        self_test: false,
    };
    let mut i = 0usize;
    while i < args.len() {
        let arg = &args[i];
        if arg == "--self-test" {
            opts.self_test = true;
            i += 1;
            continue;
        }
        if arg == "-h" || arg == "--help" {
            println!("usage: bottest-fidelity --original DIR --roundtrip DIR [--threshold F] [--text-weight F] [--json PATH] [--md PATH]\n       bottest-fidelity --self-test\n       bottest-fidelity verify-manifest --manifest PATH [--root DIR]\n       bottest-fidelity certify --manifest PATH --original DIR --roundtrip DIR [--json PATH] [--md PATH]\n       bottest-fidelity negative-controls --manifest PATH [--root DIR] [--case ID]\n       bottest-fidelity prepare-cache --manifest PATH --root DIR --cache DIR [--json PATH]\n       bottest-fidelity combined-controls --manifest PATH [--root DIR] [--cache DIR] [--case ID] [--json PATH]");
            return Err(-1);
        }
        let (flag, inline) = match arg.split_once('=') {
            Some((f, v)) => (f, Some(v.to_string())),
            None => (arg.as_str(), None),
        };
        let takes_value = matches!(
            flag,
            "--original" | "--roundtrip" | "--threshold" | "--text-weight" | "--json" | "--md"
        );
        if takes_value {
            let value = match inline {
                Some(v) => {
                    i += 1;
                    v
                }
                None => {
                    if i + 1 >= args.len() {
                        return Err(parser_error(&format!(
                            "argument {}: expected one argument",
                            flag
                        )));
                    }
                    let v = args[i + 1].clone();
                    i += 2;
                    v
                }
            };
            match flag {
                "--original" => opts.original = Some(value),
                "--roundtrip" => opts.roundtrip = Some(value),
                "--threshold" => match value.parse::<f64>() {
                    Ok(v) => opts.threshold = v,
                    Err(_) => {
                        return Err(parser_error(&format!(
                            "argument --threshold: invalid float value: '{}'",
                            value
                        )))
                    }
                },
                "--text-weight" => match value.parse::<f64>() {
                    Ok(v) => opts.text_weight = v,
                    Err(_) => {
                        return Err(parser_error(&format!(
                            "argument --text-weight: invalid float value: '{}'",
                            value
                        )))
                    }
                },
                "--json" => opts.json_path = Some(value),
                "--md" => opts.md_path = Some(value),
                _ => {}
            }
            continue;
        }
        return Err(parser_error(&format!("unrecognized arguments: {}", arg)));
    }
    Ok(opts)
}

fn write_text_file(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    fs::write(path, text).map_err(|e| e.to_string())
}

fn run() -> i32 {
    let mut args: Vec<String> = env::args().skip(1).collect();
    if let Some(first) = args.first().cloned() {
        if matches!(
            first.as_str(),
            "verify-manifest"
                | "certify"
                | "check-corpus"
                | "negative-controls"
                | "prepare-cache"
                | "combined-controls"
        ) {
            args.remove(0);
            return office_fidelity::run_cli(&first, &args);
        }
    }
    if let Some(first) = args.first().cloned() {
        match first.as_str() {
            "self-test" | "self_test" => {
                args.remove(0);
                args.insert(0, "--self-test".to_string());
            }
            "compare"
            | "run"
            | "fidelity"
            | "fx_compare"
            | "fx_extract"
            | "fx_fixtures"
            | "fx_report" => {
                args.remove(0);
            }
            _ => {}
        }
    }
    let opts = match parse_args(&args) {
        Ok(o) => o,
        Err(-1) => return 0,
        Err(code) => return code,
    };
    if opts.self_test {
        return if self_test() { 0 } else { 1 };
    }
    let original = match &opts.original {
        Some(v) => PathBuf::from(v.as_str()),
        None => {
            return parser_error("--original and --roundtrip are required (or --self-test)")
        }
    };
    let roundtrip = match &opts.roundtrip {
        Some(v) => PathBuf::from(v.as_str()),
        None => {
            return parser_error("--original and --roundtrip are required (or --self-test)")
        }
    };
    if !(0.0..=1.0).contains(&opts.threshold) {
        return parser_error("--threshold must be in [0,1]");
    }
    if opts.text_weight <= 0.0 {
        return parser_error("--text-weight must be positive");
    }
    if !original.is_dir() {
        eprintln!(
            "error: original is not a directory: {}",
            original.display()
        );
        return 2;
    }
    if !roundtrip.is_dir() {
        eprintln!(
            "error: roundtrip is not a directory: {}",
            roundtrip.display()
        );
        return 2;
    }
    let result = build_report(&original, &roundtrip, opts.threshold, opts.text_weight);
    let json_text = render_json(&result);
    let markdown_text = render_markdown(&result);
    if let Some(p) = &opts.json_path {
        if let Err(e) = write_text_file(Path::new(p), &json_text) {
            eprintln!("error: cannot write report: {}", e);
            return 2;
        }
    }
    if let Some(p) = &opts.md_path {
        if let Err(e) = write_text_file(Path::new(p), &markdown_text) {
            eprintln!("error: cannot write report: {}", e);
            return 2;
        }
    }
    if opts.json_path.is_none() && opts.md_path.is_none() {
        print!("{}", markdown_text);
    }
    let passed = result
        .get("summary")
        .map(|s| bool_at(s, "passed"))
        .unwrap_or(false);
    if passed {
        0
    } else {
        1
    }
}

fn main() {
    std::process::exit(run());
}
