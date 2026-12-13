//! Glossaries and terminology enforcement (#3096).
//!
//! A glossary is a list of source to target pairs the workspace must honour
//! everywhere a term applies: in the generated draft, in a segment a reviewer
//! edits afterwards (the same pass runs on save) and in an approved version.
//! Terms arrive as CSV, TSV, JSON or `source = target` lines, so a
//! terminologist can paste from a spreadsheet or export from a tool.
//!
//! Enforcement is deterministic rather than advisory: the model is told the
//! terms verbatim, and every returned segment is then rewritten so each term
//! appears exactly as uploaded. A term the model still skips is reported as a
//! miss instead of being silently accepted.

use serde::{Deserialize, Serialize};

/// One terminology entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlossaryTerm {
    pub source: String,
    pub target: String,
    /// Usage note shown to the reviewer, never sent to the model as prose.
    #[serde(default)]
    pub note: String,
    /// When true the casing must match exactly.
    #[serde(default)]
    pub case_sensitive: bool,
}

/// A glossary requirement one segment does not honour yet: the source term the
/// reviewer can see and the exact target form the glossary requires. The review
/// panel resolves it in place (#3544) and the server recomputes it on every read,
/// so a stale hint can never outlive the text it describes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlossaryDifference {
    pub source: String,
    pub target: String,
}

/// Terms parsed from an upload, plus the lines that were skipped.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ParsedTerms {
    pub terms: Vec<GlossaryTerm>,
    pub skipped: usize,
}

/// Accepted upload formats. `Auto` detects from the body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Auto,
    Csv,
    Tsv,
    Json,
    Lines,
}

/// Longest source or target kept for one term.
const MAX_TERM_CHARS: usize = 200;

/// Most terms one upload may add.
pub const MAX_TERMS_PER_UPLOAD: usize = 500;

/// Parses an uploaded glossary body.
#[must_use]
pub fn parse_upload(body: &str, format: Format) -> ParsedTerms {
    match format {
        Format::Json => parse_json(body),
        Format::Csv => parse_table(body, ','),
        Format::Tsv => parse_table(body, '\t'),
        Format::Lines => parse_lines(body),
        Format::Auto => parse_auto(body),
    }
}

/// Detects the format from the body, so a reviewer never has to choose one.
fn parse_auto(body: &str) -> ParsedTerms {
    let trimmed = body.trim();
    if trimmed.starts_with('[') || trimmed.starts_with('{') {
        return parse_json(trimmed);
    }
    let first = trimmed.lines().find(|line| !line.trim().is_empty());
    match first {
        Some(line) if line.contains('\t') => parse_table(trimmed, '\t'),
        Some(line) if line.contains(',') => parse_table(trimmed, ','),
        _ => parse_lines(trimmed),
    }
}

/// CSV and TSV: a header row is dropped, quoted fields are unwrapped.
fn parse_table(body: &str, separator: char) -> ParsedTerms {
    let mut parsed = ParsedTerms::default();
    let mut rows = body
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'));
    if let Some(header) = rows.next() {
        if is_header(header, separator) {
            // The header names the columns; the data starts on the next line.
        } else {
            collect_row(header, separator, &mut parsed);
        }
    }
    for row in rows {
        collect_row(row, separator, &mut parsed);
    }
    parsed
}

fn collect_row(row: &str, separator: char, parsed: &mut ParsedTerms) {
    if parsed.terms.len() >= MAX_TERMS_PER_UPLOAD {
        parsed.skipped += 1;
        return;
    }
    let fields = split_fields(row, separator);
    let term = match (fields.first(), fields.get(1)) {
        (Some(source), Some(target)) => build_term(source, target),
        _ => None,
    };
    match term {
        Some(term) => parsed.terms.push(term),
        None => parsed.skipped += 1,
    }
}

/// `source = target`, `source -> target` or `source: target` per line.
fn parse_lines(body: &str) -> ParsedTerms {
    let mut parsed = ParsedTerms::default();
    for line in body
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
    {
        if parsed.terms.len() >= MAX_TERMS_PER_UPLOAD {
            parsed.skipped += 1;
            continue;
        }
        let pair = match line.split_once('=').or_else(|| line.split_once("->")) {
            Some((source, target)) => Some((source, target)),
            None => line.split_once(':').or_else(|| line.split_once('\t')),
        };
        match pair.and_then(|(source, target)| build_term(source, target)) {
            Some(term) => parsed.terms.push(term),
            None => parsed.skipped += 1,
        }
    }
    parsed
}

/// JSON: an array of objects, an array of pairs or a source to target map.
fn parse_json(body: &str) -> ParsedTerms {
    let mut parsed = ParsedTerms::default();
    let value: serde_json::Value = match serde_json::from_str(body) {
        Ok(value) => value,
        Err(_) => {
            parsed.skipped = body.lines().filter(|line| !line.trim().is_empty()).count();
            return parsed;
        }
    };
    match value {
        serde_json::Value::Array(items) => {
            for item in items {
                if parsed.terms.len() >= MAX_TERMS_PER_UPLOAD {
                    parsed.skipped += 1;
                    continue;
                }
                let term = match &item {
                    serde_json::Value::Object(map) => {
                        let source = json_field(map, &["source", "from", "term"]);
                        let target = json_field(map, &["target", "to"]);
                        match (source, target) {
                            (Some(source), Some(target)) => build_term(&source, &target),
                            _ => None,
                        }
                    }
                    serde_json::Value::Array(pair) if pair.len() == 2 => {
                        match (pair[0].as_str(), pair[1].as_str()) {
                            (Some(source), Some(target)) => build_term(source, target),
                            _ => None,
                        }
                    }
                    _ => None,
                };
                match term {
                    Some(term) => parsed.terms.push(term),
                    None => parsed.skipped += 1,
                }
            }
        }
        serde_json::Value::Object(map) => {
            for (source, target) in &map {
                if parsed.terms.len() >= MAX_TERMS_PER_UPLOAD {
                    parsed.skipped += 1;
                    continue;
                }
                match target
                    .as_str()
                    .and_then(|target| build_term(source, target))
                {
                    Some(term) => parsed.terms.push(term),
                    None => parsed.skipped += 1,
                }
            }
        }
        _ => parsed.skipped += 1,
    }
    parsed
}

fn json_field(map: &serde_json::Map<String, serde_json::Value>, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| map.get(*key))
        .and_then(serde_json::Value::as_str)
        .map(str::to_string)
}

/// A term survives only with both sides present and short enough to display.
fn build_term(source: &str, target: &str) -> Option<GlossaryTerm> {
    let source = source.trim().trim_matches('"').trim().to_string();
    let target = target.trim().trim_matches('"').trim().to_string();
    if source.is_empty()
        || target.is_empty()
        || source.chars().count() > MAX_TERM_CHARS
        || target.chars().count() > MAX_TERM_CHARS
    {
        return None;
    }
    Some(GlossaryTerm {
        source,
        target,
        note: String::new(),
        case_sensitive: false,
    })
}

fn is_header(header: &str, separator: char) -> bool {
    let fields = split_fields(header, separator);
    fields.iter().any(|field| {
        matches!(
            field.to_ascii_lowercase().as_str(),
            "source" | "from" | "term" | "source_text" | "target" | "to" | "target_text"
        )
    })
}

/// Splits one row on the separator, honouring double quotes.
fn split_fields(row: &str, separator: char) -> Vec<String> {
    let mut fields: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    for ch in row.chars() {
        match ch {
            '"' => quoted = !quoted,
            c if c == separator && !quoted => {
                fields.push(field.trim().to_string());
                field.clear();
            }
            c => field.push(c),
        }
    }
    fields.push(field.trim().to_string());
    fields
}

/// What the enforcement pass did to one segment.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Enforcement {
    /// Terms the segment now honours verbatim.
    pub applied: Vec<String>,
    /// Terms the segment still misses.
    pub misses: Vec<String>,
}

/// Rewrites `target` so every applicable term appears exactly as uploaded.
///
/// The pass runs on the model output and again on a reviewer's edit, so the
/// guarantee holds in the draft and in the approved version alike. A term that
/// appears only with the wrong casing is rewritten; one that is already verbatim
/// is reported as applied; one that is missing is reported as a miss so the
/// caller can retry it instead of quietly claiming the term was honoured.
#[must_use]
pub fn enforce(source: &str, target: &str, terms: &[GlossaryTerm]) -> (String, Enforcement) {
    let mut text = target.to_string();
    let mut report = Enforcement::default();
    for term in terms {
        if !contains_ignore_case(source, &term.source, term.case_sensitive) {
            continue;
        }
        let rewritten = rewrite_ignore_case(&text, &term.target, false);
        if rewritten != text {
            text = rewritten;
            report.applied.push(term.source.clone());
            continue;
        }
        if contains_ignore_case(&text, &term.target, false) {
            report.applied.push(term.source.clone());
        } else {
            report.misses.push(term.source.clone());
        }
    }
    (text, report)
}

/// Glossary requirements a segment's target does not honour yet.
///
/// A term applies when its source occurs in the segment source. It is a
/// difference while the target lacks the exact form the glossary requires —
/// either the term is absent or it is present with the wrong casing. The list is
/// derived from the two texts, never persisted, so editing a segment or a
/// glossary immediately changes what the reviewer sees. A segment with no target
/// yet has nothing to compare, so it reports no difference before its first run.
#[must_use]
pub fn differences(
    source: &str,
    target: &str,
    terms: &[GlossaryTerm],
) -> Vec<GlossaryDifference> {
    if target.trim().is_empty() {
        return Vec::new();
    }
    let mut out: Vec<GlossaryDifference> = Vec::new();
    for term in terms {
        if !contains_ignore_case(source, &term.source, term.case_sensitive) {
            continue;
        }
        let normalized = rewrite_ignore_case(target, &term.target, false);
        if normalized == target && contains_ignore_case(target, &term.target, false) {
            continue;
        }
        let difference = GlossaryDifference {
            source: term.source.clone(),
            target: term.target.clone(),
        };
        if !out.contains(&difference) {
            out.push(difference);
        }
    }
    out
}

/// Fills each segment's [`GlossaryDifference`] list from the draft's terms.
/// Segments are reviewed side by side, so the annotation travels with the
/// segment payload instead of a second lookup the panel would have to join.
pub fn annotate(segments: &mut [super::types::Segment], terms: &[GlossaryTerm]) {
    for segment in segments {
        segment.glossary_differences = differences(&segment.source, &segment.target, terms);
    }
}

/// True when `needle` occurs in `haystack`.
fn contains_ignore_case(haystack: &str, needle: &str, case_sensitive: bool) -> bool {
    let window: Vec<char> = needle.chars().collect();
    if window.is_empty() {
        return true;
    }
    let mut seen: Vec<char> = Vec::with_capacity(window.len());
    for ch in haystack.chars() {
        if seen.len() == window.len() {
            seen.remove(0);
        }
        seen.push(ch);
        if seen.len() == window.len() && same_chars_slice(&seen, &window, case_sensitive) {
            return true;
        }
    }
    false
}

/// Replaces every occurrence of `needle` with the exact `needle`, which
/// normalises the casing the model chose.
fn rewrite_ignore_case(haystack: &str, needle: &str, case_sensitive: bool) -> String {
    let window: Vec<char> = needle.chars().collect();
    if window.is_empty() {
        return haystack.to_string();
    }
    let mut out = String::with_capacity(haystack.len());
    let mut seen: Vec<char> = Vec::with_capacity(window.len());
    for ch in haystack.chars() {
        if seen.len() == window.len() {
            let oldest = seen.remove(0);
            out.push(oldest);
        }
        seen.push(ch);
        if seen.len() == window.len() && same_chars_slice(&seen, &window, case_sensitive) {
            out.push_str(needle);
            seen.clear();
        }
    }
    for ch in &seen {
        out.push(*ch);
    }
    out
}

fn same_chars_slice(chars: &[char], window: &[char], case_sensitive: bool) -> bool {
    if chars.len() != window.len() {
        return false;
    }
    chars
        .iter()
        .zip(window.iter())
        .all(|(left, right)| same_char(*left, *right, case_sensitive))
}

fn same_char(left: char, right: char, case_sensitive: bool) -> bool {
    if case_sensitive {
        left == right
    } else {
        // ASCII folding only: a non-ASCII letter falls back to an exact
        // comparison, which is stricter and never invents a match.
        left.eq_ignore_ascii_case(&right)
    }
}

#[cfg(test)]
#[path = "glossary_tests.rs"]
mod glossary_tests;
