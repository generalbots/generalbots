//! Minimal CSS parser, media-query matcher and length helper for batch 49.

use regex::Regex;

#[derive(Clone, Debug)]
pub struct Declaration {
    pub prop: String,
    pub value: String,
    pub important: bool,
}

#[derive(Clone, Debug)]
pub struct Rule {
    pub selector: String,
    pub declarations: Vec<Declaration>,
    pub media: Vec<String>,
    pub order: usize,
}

pub fn split_top_level(text: &str, separator: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut buffer = String::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    for ch in text.chars() {
        if let Some(active) = quote {
            buffer.push(ch);
            if ch == active {
                quote = None;
            }
            continue;
        }
        if ch == '"' || ch == '\'' {
            quote = Some(ch);
            buffer.push(ch);
            continue;
        }
        if ch == '(' || ch == '[' {
            depth += 1;
        }
        if ch == ')' || ch == ']' {
            depth -= 1;
        }
        if ch == separator && depth == 0 {
            out.push(buffer.clone());
            buffer.clear();
            continue;
        }
        buffer.push(ch);
    }
    if !buffer.trim().is_empty() {
        out.push(buffer);
    }
    out
}

pub fn matching_brace(text: &str, open: usize) -> usize {
    let bytes = text.as_bytes();
    let mut depth = 0i32;
    let mut index = open;
    while index < bytes.len() {
        if bytes[index] == b'{' {
            depth += 1;
        } else if bytes[index] == b'}' {
            depth -= 1;
            if depth == 0 {
                return index;
            }
        }
        index += 1;
    }
    text.len().saturating_sub(1)
}

pub fn parse_declarations(body: &str) -> Vec<Declaration> {
    let important_re = match Regex::new(r"(?i)!important\s*$") {
        Ok(value) => value,
        Err(_) => return Vec::new(),
    };
    let mut out = Vec::new();
    for chunk in split_top_level(body, ';') {
        let colon = match chunk.find(':') {
            Some(pos) => pos,
            None => continue,
        };
        let prop = chunk[..colon].trim().to_ascii_lowercase();
        let raw = chunk[colon + 1..].trim();
        let important = important_re.is_match(raw);
        let value = important_re.replace(raw, "").trim().to_string();
        if !prop.is_empty() && !value.is_empty() {
            out.push(Declaration { prop, value, important });
        }
    }
    out
}

pub fn strip_css_comments(css: &str) -> String {
    match Regex::new(r"(?s)/\*.*?\*/") {
        Ok(re) => re.replace_all(css, "").into_owned(),
        Err(_) => css.to_string(),
    }
}

fn starts_with_ci(text: &str, prefix: &str) -> bool {
    text.len() >= prefix.len() && text[..prefix.len()].eq_ignore_ascii_case(prefix)
}

pub fn parse_css_rules(css: &str) -> Vec<Rule> {
    let clean = strip_css_comments(css);
    let mut rules = Vec::new();
    walk_rules(&clean, Vec::new(), &mut rules);
    rules
}

fn walk_rules(text: &str, media: Vec<String>, out: &mut Vec<Rule>) {
    let mut index = 0usize;
    while index < text.len() {
        let open_rel = match text[index..].find('{') {
            Some(pos) => pos,
            None => break,
        };
        let open = index + open_rel;
        let close = matching_brace(text, open);
        let mut prelude = text[index..open].trim().to_string();
        if let Some(semi) = prelude.rfind(';') {
            prelude = prelude[semi + 1..].trim().to_string();
        }
        let body = &text[open + 1..close];
        if starts_with_ci(&prelude, "@media") {
            let mut next_media = media.clone();
            let query = prelude[6..].trim().to_string();
            if !query.is_empty() {
                next_media.push(query);
            }
            walk_rules(body, next_media, out);
        } else if !prelude.is_empty() && !prelude.starts_with('@') {
            let declarations = parse_declarations(body);
            for selector in split_top_level(&prelude, ',') {
                let trimmed = selector.trim();
                if trimmed.is_empty() {
                    continue;
                }
                out.push(Rule {
                    selector: trimmed.to_string(),
                    declarations: declarations.clone(),
                    media: media.clone(),
                    order: out.len(),
                });
            }
        }
        index = close + 1;
    }
}

pub fn css_block<'a>(source: &'a str, selector: &str) -> &'a str {
    let start = match source.find(selector) {
        Some(pos) => pos,
        None => { assert!(false, "missing CSS block: {selector}"); loop {} },
    };
    let open_rel = match source[start..].find('{') {
        Some(pos) => pos,
        None => { assert!(false, "missing opening brace for {selector}"); loop {} },
    };
    let open = start + open_rel;
    let close = matching_brace(source, open);
    &source[open + 1..close]
}

fn media_feature_matches(feature: &str, width: f64, height: f64, coarse: bool) -> bool {
    let text = feature.trim().to_ascii_lowercase();
    if text.is_empty() || text == "screen" || text == "only screen" || text == "all" {
        return true;
    }
    if text == "print" {
        return false;
    }
    if let Ok(re) = Regex::new(r"^\(\s*(max|min)-width\s*:\s*([\d.]+)px\s*\)$") {
        if let Some(caps) = re.captures(&text) {
            let value = caps[2].parse::<f64>().unwrap_or(0.0);
            return if &caps[1] == "max" { width <= value } else { width >= value };
        }
    }
    if let Ok(re) = Regex::new(r"^\(\s*(max|min)-height\s*:\s*([\d.]+)px\s*\)$") {
        if let Some(caps) = re.captures(&text) {
            let value = caps[2].parse::<f64>().unwrap_or(0.0);
            return if &caps[1] == "max" { height <= value } else { height >= value };
        }
    }
    if let Ok(re) = Regex::new(r"^\(\s*pointer\s*:\s*(coarse|fine)\s*\)$") {
        if let Some(caps) = re.captures(&text) {
            return if &caps[1] == "coarse" { coarse } else { !coarse };
        }
    }
    false
}

pub fn media_matches(media: &[String], width: f64, height: f64, coarse: bool) -> bool {
    let and_re = match Regex::new(r"(?i)\s+and\s+") {
        Ok(value) => value,
        Err(_) => return false,
    };
    media.iter().all(|query| {
        split_top_level(query, ',').iter().any(|alternative| {
            let lowered = alternative.trim().to_ascii_lowercase();
            let parts: Vec<&str> = and_re.split(&lowered).collect();
            parts.iter().all(|part| media_feature_matches(*part, width, height, coarse))
        })
    })
}

pub fn px_value(value: &str, viewport_width: f64) -> Option<f64> {
    let text = value.trim();
    if let Ok(re) = Regex::new(r"(?i)^min\(\s*([\d.]+)vw\s*,\s*([\d.]+)px\s*\)$") {
        if let Some(caps) = re.captures(text) {
            let vw = caps[1].parse::<f64>().ok()?;
            let px = caps[2].parse::<f64>().ok()?;
            return Some((vw * viewport_width / 100.0).min(px));
        }
    }
    if let Ok(re) = Regex::new(r"(?i)^-?[\d.]+px$") {
        if re.is_match(text) {
            return text
                .trim_end_matches(|c: char| c.is_ascii_alphabetic())
                .parse::<f64>()
                .ok();
        }
    }
    if let Ok(re) = Regex::new(r"(?i)^[\d.]+vw$") {
        if re.is_match(text) {
            return text
                .trim_end_matches(|c: char| c.is_ascii_alphabetic())
                .parse::<f64>()
                .ok()
                .map(|value| value * viewport_width / 100.0);
        }
    }
    None
}
