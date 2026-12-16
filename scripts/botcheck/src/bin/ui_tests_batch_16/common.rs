//! Shared utilities for the offline Rust port of the #4185 UI test batch.

use std::fs;
use std::path::PathBuf;

use regex::Regex;

pub fn repo_root() -> PathBuf {
    if let Some(dir) = option_env!("CARGO_MANIFEST_DIR") {
        let base = PathBuf::from(dir);
        if let Some(root) = base.parent().and_then(|parent| parent.parent()) {
            if root.join("botui").is_dir() {
                return root.to_path_buf();
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        for dir in cwd.ancestors() {
            if dir.join("botui").is_dir() {
                return dir.to_path_buf();
            }
        }
    }
    PathBuf::from(".")
}

pub fn read_repo_file(relative: &str) -> Result<String, String> {
    let path = repo_root().join(relative);
    fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))
}

pub fn html_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// JavaScript `encodeURIComponent`.
pub fn js_encode_uri_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.as_bytes() {
        let ch = *byte as char;
        let unreserved = byte.is_ascii_alphanumeric()
            || matches!(ch, '-' | '_' | '.' | '!' | '~' | '*' | '\'' | '(' | ')');
        if unreserved {
            out.push(ch);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub fn translate_template(template: &str, params: &[(&str, &str)]) -> String {
    let mut text = template.to_string();
    for (name, value) in params {
        if let Ok(re) = Regex::new(&format!(r"\{{\s*\$?{}\s*\}}", regex::escape(name))) {
            text = re
                .replace_all(&text, |_: &regex::Captures<'_>| value.to_string())
                .into_owned();
        }
    }
    text
}

pub fn count_matches(haystack: &str, needle: &str) -> usize {
    if needle.is_empty() {
        return 0;
    }
    haystack.matches(needle).count()
}
