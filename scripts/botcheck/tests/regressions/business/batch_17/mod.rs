//! Rust ports of the offline JS suites from `pending.txt` lines 129-136.
//!
//! The original Node tests loaded shipped browser modules into a tiny VM.
//! Here the pure model/DOM logic is reimplemented in Rust and the same fixtures
//! and assertions are exercised, alongside source-level contract checks on the
//! shipped JavaScript, HTML and Rust files.

pub mod consent;
pub mod hierarchy;
pub mod hierarchy_form;
pub mod hierarchy_model;
pub mod hierarchy_view;
pub mod hr_candidates;
pub mod outcome;
pub mod runs;
pub mod weekly_review;
pub mod weekly_review_fixture;
pub mod weekly_review_tests;

use regex::Regex;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

pub fn repo_root() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    match manifest.parent().and_then(Path::parent) {
        Some(root) => root.to_path_buf(),
        None => manifest,
    }
}

pub fn read_repo(relative: &str) -> String {
    let path = repo_root().join(relative);
    match fs::read_to_string(path) {
        Ok(text) => text,
        Err(_) => String::new(),
    }
}

pub fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub fn encode_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        let ch = byte as char;
        let unreserved = ch.is_ascii_alphanumeric()
            || matches!(ch, '-' | '_' | '.' | '~' | '!' | '\'' | '(' | ')' | '*');
        if unreserved {
            out.push(ch);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub fn regex_is_match(pattern: &str, text: &str) -> bool {
    match Regex::new(pattern) {
        Ok(regex) => regex.is_match(text),
        Err(_) => false,
    }
}

pub fn field_str<'a>(value: &'a Value, key: &str) -> &'a str {
    match value.get(key) {
        Some(Value::String(text)) => text.as_str(),
        _ => "",
    }
}

pub fn interpolate(template: &str, params: &[(&str, String)]) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find('}') {
            Some(close) => {
                let inside = after[..close].trim();
                let stripped = match inside.strip_prefix('$') {
                    Some(value) => value.trim(),
                    None => inside,
                };
                let replaced = params
                    .iter()
                    .find(|(key, _)| *key == stripped)
                    .map(|(_, value)| value.as_str());
                match replaced {
                    Some(value) => out.push_str(value),
                    None => {
                        out.push('{');
                        out.push_str(&after[..close]);
                        out.push('}');
                    }
                }
                rest = &after[close + 1..];
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}
