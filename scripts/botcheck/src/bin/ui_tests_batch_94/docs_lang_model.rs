//! Pure Rust model of the Docs language helpers (#2484).

use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub word: String,
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    pub kind: String,
    pub group: String,
    pub start: usize,
    pub end: usize,
    pub original: String,
    pub replacement: Option<String>,
    pub suggestions: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub start: usize,
    pub end: usize,
    pub replacement: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AutoResult {
    pub text: String,
    pub changes: Vec<Change>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub words: usize,
    pub sentences: usize,
    pub syllables: usize,
    pub average_sentence: f64,
    pub flesch: Option<f64>,
    pub language: String,
    pub issues: usize,
}
pub fn word_tokens(text: &str) -> Vec<Token> {
    let rx = match Regex::new(r"[A-Za-zÀ-ÖØ-öø-ÿ][A-Za-zÀ-ÖØ-öø-ÿ'’-]*") {
        Ok(rx) => rx,
        Err(_) => return Vec::new(),
    };
    rx.find_iter(text)
        .map(|m| Token { word: m.as_str().to_string(), start: m.start(), end: m.end() })
        .collect()
}

pub fn edit_distance(left: &str, right: &str) -> usize {
    let x: Vec<char> = left.to_lowercase().chars().collect();
    let y: Vec<char> = right.to_lowercase().chars().collect();
    if x == y {
        return 0;
    }
    if x.is_empty() {
        return y.len();
    }
    if y.is_empty() {
        return x.len();
    }
    let mut previous: Vec<usize> = (0..=y.len()).collect();
    let mut current = vec![0usize; y.len() + 1];
    for i in 1..=x.len() {
        current[0] = i;
        for j in 1..=y.len() {
            let cost = if x[i - 1] == y[j - 1] { 0 } else { 1 };
            current[j] = (previous[j] + 1)
                .min(current[j - 1] + 1)
                .min(previous[j - 1] + cost);
        }
        previous.copy_from_slice(&current);
    }
    previous[y.len()]
}

pub fn match_case(source: &str, candidate: &str) -> String {
    let first = match source.chars().next() {
        Some(value) => value,
        None => return candidate.to_string(),
    };
    if first.to_uppercase().next() != Some(first) {
        return candidate.to_string();
    }
    let mut out = String::new();
    let mut chars = candidate.chars();
    if let Some(head) = chars.next() {
        for upper in head.to_uppercase() {
            out.push(upper);
        }
        out.extend(chars);
    }
    out
}

pub fn suggestions_for(word: &str, known: &[String], limit: usize) -> Vec<String> {
    let lower = word.to_lowercase();
    let lower_len = lower.chars().count();
    let mut ranked: Vec<(usize, usize, String)> = Vec::new();
    for candidate in known {
        if *candidate == lower {
            continue;
        }
        let distance = edit_distance(&lower, candidate);
        if distance > 2 {
            continue;
        }
        let candidate_len = candidate.chars().count() as isize;
        if (candidate_len - lower_len as isize).abs() > 2 {
            continue;
        }
        let prefix = if candidate.chars().next() == lower.chars().next() { 0 } else { 1 };
        ranked.push((distance, prefix, candidate.clone()));
    }
    ranked.sort_by(|a, b| {
        a.0.cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2))
    });
    let cap = if limit == 0 { 3 } else { limit };
    ranked
        .into_iter()
        .take(cap)
        .map(|(_, _, candidate)| match_case(word, &candidate))
        .collect()
}

pub fn check_spelling(
    text: &str,
    known: &BTreeSet<String>,
    ignored_once: &BTreeSet<String>,
) -> Vec<Issue> {
    let known_list: Vec<String> = known.iter().cloned().collect();
    let mut issues = Vec::new();
    for token in word_tokens(text) {
        let lower = token.word.to_lowercase();
        if known.contains(&lower) || ignored_once.contains(&lower) {
            continue;
        }
        if lower.chars().count() < 3 {
            continue;
        }
        if matches!(lower.chars().next(), Some(ch) if ch.is_ascii_digit()) {
            continue;
        }
        let suggestions = suggestions_for(&token.word, &known_list, 3);
        let replacement = suggestions.first().cloned();
        issues.push(Issue {
            kind: "spelling".to_string(),
            group: "spelling".to_string(),
            start: token.start,
            end: token.end,
            original: token.word,
            replacement,
            suggestions,
        });
    }
    issues
}

pub fn known_set(
    base: &[String],
    domains: &BTreeMap<String, Vec<String>>,
    enabled: &BTreeMap<String, bool>,
    extra: &[String],
) -> BTreeSet<String> {
    let mut known = BTreeSet::new();
    let mut add = |word: &str| {
        let clean = word.trim().to_lowercase();
        if !clean.is_empty() && !clean.contains(' ') {
            known.insert(clean);
        }
    };
    for word in base {
        add(word);
    }
    for (domain, terms) in domains {
        if matches!(enabled.get(domain), Some(true)) {
            for term in terms {
                add(term);
            }
        }
    }
    for word in extra {
        add(word);
    }
    drop(add);
    known
}

pub fn thesaurus_lookup(word: &str, table: &BTreeMap<String, Vec<String>>) -> Vec<String> {
    let clean = word.trim().to_lowercase();
    if clean.is_empty() {
        return Vec::new();
    }
    match table.get(&clean) {
        Some(values) => values.clone(),
        None => Vec::new(),
    }
}

pub fn thesaurus_set_results(word: &str, table: &BTreeMap<String, Vec<String>>) -> Vec<String> {
    thesaurus_lookup(word, table)
        .iter()
        .map(|candidate| match_case(word, candidate))
        .collect()
}

pub fn autoformat_text(text: &str, lists: bool) -> AutoResult {
    let chars: Vec<char> = text.chars().collect();
    let mut changes = Vec::new();
    let mut index = 0usize;
    while index < chars.len() {
        let ch = chars[index];
        if ch == '-' && chars.get(index + 1) == Some(&'-') {
            let mut end = index;
            while chars.get(end) == Some(&'-') {
                end += 1;
            }
            changes.push(Change { start: index, end, replacement: "\u{2014}".to_string() });
            index = end;
            continue;
        }
        if ch == '"' {
            let close = (index + 1..chars.len()).find(|&j| chars[j] == '"');
            if let Some(close) = close {
                changes.push(Change { start: index, end: index + 1, replacement: "\u{201C}".to_string() });
                changes.push(Change { start: close, end: close + 1, replacement: "\u{201D}".to_string() });
                index = close + 1;
                continue;
            }
            index += 1;
            continue;
        }
        if ch == '\'' {
            let prev = if index > 0 { Some(chars[index - 1]) } else { None };
            let next = chars.get(index + 1).copied();
            let is_letter = |c: char| c.is_ascii_alphabetic() || ('\u{C0}'..='\u{FF}').contains(&c);
            let prev_letter = matches!(prev, Some(c) if is_letter(c));
            let next_letter = matches!(next, Some(c) if is_letter(c));
            if prev_letter && next_letter {
                changes.push(Change { start: index, end: index + 1, replacement: "\u{2019}".to_string() });
                index += 1;
                continue;
            }
            let close = (index + 1..chars.len()).find(|&j| chars[j] == '\'');
            if let Some(close) = close {
                changes.push(Change { start: index, end: index + 1, replacement: "\u{2018}".to_string() });
                changes.push(Change { start: close, end: close + 1, replacement: "\u{2019}".to_string() });
                index = close + 1;
                continue;
            }
            index += 1;
            continue;
        }
        if lists
            && (ch == '-' || ch == '*')
            && (index == 0 || chars[index - 1] == '\n')
            && chars.get(index + 1) == Some(&' ')
        {
            changes.push(Change { start: index, end: index + 2, replacement: "\u{2022} ".to_string() });
            index += 2;
            continue;
        }
        index += 1;
    }
    let mut out = chars.clone();
    let mut ordered = changes.clone();
    ordered.sort_by(|a, b| b.start.cmp(&a.start));
    for change in ordered {
        if change.start <= change.end && change.end <= out.len() {
            let replacement: Vec<char> = change.replacement.chars().collect();
            out.splice(change.start..change.end, replacement);
        }
    }
    AutoResult { text: out.into_iter().collect(), changes }
}

pub fn count_syllables(word: &str) -> usize {
    let clean: String = word
        .to_lowercase()
        .chars()
        .filter(|ch| ch.is_ascii_lowercase())
        .collect();
    if clean.is_empty() {
        return 0;
    }
    if clean.chars().count() <= 3 {
        return 1;
    }
    let trim_rx = match Regex::new(r"(?:[^laeiouy]es|ed|[^laeiouy]e)$") {
        Ok(rx) => rx,
        Err(_) => return 1,
    };
    let trimmed = trim_rx.replace(&clean, "").into_owned();
    let trimmed = match trimmed.strip_prefix('y') {
        Some(rest) => rest.to_string(),
        None => trimmed,
    };
    let group_rx = match Regex::new(r"[aeiouy]{1,2}") {
        Ok(rx) => rx,
        Err(_) => return 1,
    };
    let count = group_rx.find_iter(&trimmed).count();
    if count == 0 { 1 } else { count }
}

pub fn sentence_parts(text: &str) -> Vec<String> {
    let source = text.trim();
    if source.is_empty() {
        return Vec::new();
    }
    let rx = match Regex::new(r"[.!?]+(?:\s+|$)") {
        Ok(rx) => rx,
        Err(_) => return Vec::new(),
    };
    rx.split(source)
        .map(|part| part.trim().to_string())
        .filter(|part| !part.is_empty())
        .collect()
}

pub fn round_metric(value: f64, digits: i32) -> f64 {
    let factor = 10f64.powi(digits);
    (value * factor).round() / factor
}

pub fn build_report(text: &str, language: &str, issue_count: usize) -> Report {
    let words = word_tokens(text).len();
    let sentences = sentence_parts(text).len();
    let syllables: usize = word_tokens(text)
        .iter()
        .map(|token| count_syllables(&token.word))
        .sum();
    let average_sentence = if sentences > 0 {
        round_metric(words as f64 / sentences as f64, 1)
    } else {
        0.0
    };
    let flesch = if words > 0 && sentences > 0 {
        Some(round_metric(
            206.835 - 1.015 * (words as f64 / sentences as f64)
                - 84.6 * (syllables as f64 / words as f64),
            1,
        ))
    } else {
        None
    };
    Report {
        words,
        sentences,
        syllables,
        average_sentence,
        flesch,
        language: language.to_string(),
        issues: issue_count,
    }
}

pub fn language_name(catalog: &[(String, String, String)], code: &str) -> String {
    for (entry_code, _key, label) in catalog {
        if entry_code == code {
            return label.clone();
        }
    }
    code.to_string()
}

pub fn comma_spacing_issues(text: &str) -> Vec<(usize, usize, String)> {
    let rx = match Regex::new(r",([^\d\s])") {
        Ok(rx) => rx,
        Err(_) => return Vec::new(),
    };
    let mut issues = Vec::new();
    for cap in rx.captures_iter(text) {
        let whole = match cap.get(0) {
            Some(value) => value,
            None => continue,
        };
        let first = match cap.get(1) {
            Some(value) => value.as_str(),
            None => continue,
        };
        issues.push((whole.start(), whole.end(), format!(", {first}")));
    }
    issues
}
