//! Full-model search and replace for the docs virtualize port.

use super::virtual_model::{flat_text, kind_of, reindex, Block, Model};
use regex::RegexBuilder;
use std::collections::BTreeMap;

#[derive(Clone, Default)]
pub(super) struct SearchOptions {
    pub(super) regex: bool,
    pub(super) match_case: bool,
    pub(super) whole_word: bool,
    pub(super) style: Option<String>,
    pub(super) scope: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SearchMatch {
    pub(super) block_index: usize,
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) text: String,
    pub(super) page: usize,
}

fn style_allows(block: &Block, style: Option<&str>) -> bool {
    let style = match style {
        Some(value) if !value.is_empty() && value != "any" => value,
        _ => return true,
    };
    let lower = block.html.to_ascii_lowercase();
    match style {
        "bold" => lower.contains("<b>") || lower.contains("<b ") || lower.contains("<strong"),
        "italic" => lower.contains("<i>") || lower.contains("<i ") || lower.contains("<em"),
        "heading" => {
            let bytes = block.kind.as_bytes();
            bytes.len() == 2 && bytes[0] == b'h' && bytes[1] >= b'1' && bytes[1] <= b'6'
        }
        _ => true,
    }
}

fn build_pattern(query: &str, options: &SearchOptions) -> Option<regex::Regex> {
    let mut source = if options.regex {
        query.to_string()
    } else {
        regex::escape(query)
    };
    if options.whole_word && !options.regex {
        source = format!("\\b{source}\\b");
    }
    RegexBuilder::new(&source)
        .case_insensitive(!options.match_case)
        .build()
        .ok()
}

pub(super) fn search(model: &Model, query: &str, options: &SearchOptions) -> Vec<SearchMatch> {
    let mut out = Vec::new();
    if query.is_empty() {
        return out;
    }
    let pattern = match build_pattern(query, options) {
        Some(value) => value,
        None => return out,
    };
    if let Some(scope) = &options.scope {
        if !scope.is_empty() && scope.as_str() != "all" && scope.as_str() != "body" {
            return out;
        }
    }
    for (index, block) in model.blocks.iter().enumerate() {
        if !style_allows(block, options.style.as_deref()) {
            continue;
        }
        let text = block.text.as_str();
        for found in pattern.find_iter(text) {
            out.push(SearchMatch {
                block_index: index,
                start: found.start(),
                end: found.end(),
                text: found.as_str().to_string(),
                page: block.page,
            });
        }
    }
    out
}

enum Token {
    Text { raw: String, start: usize, end: usize },
    Tag { raw: String },
}

pub(super) fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn tag_end(text: &str, at: usize) -> usize {
    let bytes = text.as_bytes();
    let mut quote = 0u8;
    let mut i = at + 1;
    while i < bytes.len() {
        let ch = bytes[i];
        if quote != 0 {
            if ch == quote {
                quote = 0;
            }
        } else if ch == b'\'' || ch == b'"' {
            quote = ch;
        } else if ch == b'>' {
            return i;
        }
        i += 1;
    }
    if text.is_empty() { 0 } else { text.len() - 1 }
}

fn tokenize(html: &str) -> Vec<Token> {
    let text = html.to_string();
    let mut tokens = Vec::new();
    let mut i = 0usize;
    let mut plain_start = 0usize;
    while i < text.len() {
        let lt = match text[i..].find('<') {
            Some(pos) => i + pos,
            None => break,
        };
        if lt > i {
            let raw = text[i..lt].to_string();
            let before = super::virtual_model::decode(&raw);
            tokens.push(Token::Text {
                raw,
                start: plain_start,
                end: plain_start + before.len(),
            });
            plain_start += before.len();
        }
        let end = if text[lt..].starts_with("<!--") {
            match text[lt + 4..].find("-->") {
                Some(pos) => lt + 4 + pos + 2,
                None => text.len().saturating_sub(1),
            }
        } else {
            tag_end(&text, lt)
        };
        tokens.push(Token::Tag { raw: text[lt..=end].to_string() });
        i = end + 1;
    }
    if i < text.len() {
        let raw = text[i..].to_string();
        let tail = super::virtual_model::decode(&raw);
        tokens.push(Token::Text {
            raw,
            start: plain_start,
            end: plain_start + tail.len(),
        });
    }
    tokens
}

pub(super) fn apply_matches(html: &str, matches: &[(usize, usize, String)]) -> String {
    let mut tokens = tokenize(html);
    let mut edits: Vec<Vec<(usize, usize, String)>> = vec![Vec::new(); tokens.len()];
    let mut ordered: Vec<(usize, usize, String)> = matches.to_vec();
    ordered.sort_by_key(|item| item.0);
    for matched in &ordered {
        let mut token_index = 0usize;
        for token in &tokens {
            if let Token::Text { start, end, .. } = token {
                let from = matched.0.max(*start);
                let to = matched.1.min(*end);
                if from < to {
                    let replacement = if from == matched.0 { matched.2.clone() } else { String::new() };
                    edits[token_index].push((from - *start, to - *start, replacement));
                }
            }
            token_index += 1;
        }
    }
    let mut out = String::new();
    for (index, token) in tokens.iter_mut().enumerate() {
        match token {
            Token::Tag { raw } => out.push_str(raw.as_str()),
            Token::Text { raw, .. } => {
                let mut plain = super::virtual_model::decode(raw.as_str());
                let mut list = edits[index].clone();
                list.sort_by(|a, b| b.0.cmp(&a.0));
                for (start, end, replacement) in list {
                    if start <= plain.len() && end <= plain.len() && start <= end {
                        plain = format!("{}{}{}", &plain[..start], replacement, &plain[end..]);
                    }
                }
                out.push_str(&escape_html(&plain));
            }
        }
    }
    out
}

#[derive(Clone, Debug)]
pub(super) struct ReplaceResult {
    pub(super) count: usize,
    pub(super) changed: Vec<usize>,
    pub(super) first: Option<SearchMatch>,
}

pub(super) fn replace(
    model: &mut Model,
    query: &str,
    options: &SearchOptions,
    replacement: &str,
    mode: &str,
    target: Option<(usize, usize, usize)>,
) -> ReplaceResult {
    if build_pattern(query, options).is_none() {
        return ReplaceResult { count: 0, changed: Vec::new(), first: None };
    }
    let mut matches = search(model, query, options);
    if mode == "one" {
        if let Some((block_index, start, end)) = target {
            matches.retain(|item| {
                item.block_index == block_index && item.start == start && item.end == end
            });
            matches.truncate(1);
        }
    }
    let count = matches.len();
    let first = matches.first().cloned();
    let mut by_block: BTreeMap<usize, Vec<(usize, usize, String)>> = BTreeMap::new();
    for item in &matches {
        by_block
            .entry(item.block_index)
            .or_default()
            .push((item.start, item.end, replacement.to_string()));
    }
    let mut changed = Vec::new();
    for (index, entries) in by_block {
        let html = match model.blocks.get(index) {
            Some(block) => block.html.clone(),
            None => continue,
        };
        let next = apply_matches(&html, &entries);
        if next == html {
            continue;
        }
        if let Some(block) = model.blocks.get_mut(index) {
            block.html = next;
            block.text = flat_text(&block.html);
            block.kind = kind_of(&block.html);
            block.measured_height = 0;
        }
        changed.push(index);
    }
    if !changed.is_empty() {
        reindex(model);
    }
    ReplaceResult { count, changed, first }
}
