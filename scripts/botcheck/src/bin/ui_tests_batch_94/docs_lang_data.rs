//! Shipped catalog parsers for the Docs language Rust port (#2484).

use regex::Regex;
use std::collections::BTreeMap;
pub fn parse_core_words(data: &str) -> Vec<String> {
    let start = match data.find("var CORE = (") {
        Some(value) => value,
        None => {
            assert!(false, "CORE literal missing");
            return Vec::new();
        }
    };
    let rest = &data[start..];
    let end = match rest.find(").split") {
        Some(value) => value,
        None => {
            assert!(false, "CORE split missing");
            return Vec::new();
        }
    };
    let block = &rest[..end];
    let rx = match Regex::new(r#""((?:\\.|[^"])*)""#) {
        Ok(rx) => rx,
        Err(_) => return Vec::new(),
    };
    let mut joined = String::new();
    for cap in rx.captures_iter(block) {
        if let Some(text) = cap.get(1) {
            joined.push_str(&text.as_str().replace("\\\"", "\"").replace("\\\\", "\\"));
        }
    }
    joined.split_whitespace().map(|word| word.to_string()).collect()
}

pub fn parse_domain_terms(data: &str) -> BTreeMap<String, Vec<String>> {
    let mut map = BTreeMap::new();
    for domain in ["legal", "medical", "financial", "public"] {
        let pattern = format!(r#"{domain}:\s*"([^"]*)""#);
        let rx = match Regex::new(&pattern) {
            Ok(rx) => rx,
            Err(_) => continue,
        };
        if let Some(cap) = rx.captures(data) {
            if let Some(body) = cap.get(1) {
                map.insert(
                    domain.to_string(),
                    body.as_str().split_whitespace().map(|word| word.to_string()).collect(),
                );
            }
        }
    }
    map
}

pub fn parse_languages(data: &str) -> Vec<(String, String, String)> {
    let rx = match Regex::new(r#"\["([a-z]+)",\s*"(docs-lang-lang-[a-z]+)",\s*"([^"]+)"\]"#) {
        Ok(rx) => rx,
        Err(_) => return Vec::new(),
    };
    let mut catalog = Vec::new();
    for cap in rx.captures_iter(data) {
        let code = match cap.get(1) {
            Some(value) => value.as_str().to_string(),
            None => continue,
        };
        let key = match cap.get(2) {
            Some(value) => value.as_str().to_string(),
            None => continue,
        };
        let label = match cap.get(3) {
            Some(value) => value.as_str().to_string(),
            None => continue,
        };
        catalog.push((code, key, label));
    }
    catalog
}

pub fn parse_thesaurus(data: &str) -> BTreeMap<String, Vec<String>> {
    let mut map = BTreeMap::new();
    let rx = match Regex::new(r#""([a-z]+)":\s*\[([^\]]*)\]"#) {
        Ok(rx) => rx,
        Err(_) => return map,
    };
    let item_rx = match Regex::new(r#""([^"]+)""#) {
        Ok(rx) => rx,
        Err(_) => return map,
    };
    for cap in rx.captures_iter(data) {
        let key = match cap.get(1) {
            Some(value) => value.as_str().to_string(),
            None => continue,
        };
        let body = match cap.get(2) {
            Some(value) => value.as_str(),
            None => continue,
        };
        let mut values = Vec::new();
        for item in item_rx.captures_iter(body) {
            if let Some(value) = item.get(1) {
                values.push(value.as_str().to_string());
            }
        }
        map.insert(key, values);
    }
    map
}
