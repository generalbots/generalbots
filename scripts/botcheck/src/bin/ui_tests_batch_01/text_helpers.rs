//! Small Rust reimplementations of the text/catalog helpers exercised by
//! `about_fluent_placeholders.test.js` and
//! `assistant_locale_parity.test.js`.

use regex::{NoExpand, Regex};
use std::collections::BTreeMap;

/// Port of the About `t(key, fallback, params)` helper.
///
/// `gbt_value` is the raw value returned by `window.gbT(key, fallback, params)`.
/// The helper then replaces single-brace fallback tokens and Fluent
/// `{ $name }` tokens for every supplied parameter.
pub fn about_t(
    gbt_value: Option<&str>,
    fallback: &str,
    params: &[(&str, &str)],
) -> String {
    let mut value = gbt_value.unwrap_or(fallback).to_string();
    if params.is_empty() {
        return value;
    }
    for (name, param) in params {
        let pattern = format!(r"\{{\s*\$?{}\s*\}}", regex::escape(name));
        let re = match Regex::new(&pattern) {
            Ok(re) => re,
            Err(err) => {
                assert!(false, "valid placeholder regex: {err}");
                continue;
            }
        };
        let replacement = (*param).to_string();
        value = re
            .replace_all(&value, NoExpand(replacement.as_str()))
            .into_owned();
    }
    value
}

/// Parse the object literal lines written by
/// `botui/ui/suite/assistant/i18n/<locale>.js`.
pub fn parse_bundled_catalog(source: &str) -> BTreeMap<String, String> {
    let line_re = match Regex::new(r#"^\s*"([^"]+)"\s*:\s*"(.*)"\s*,?\s*$"#) {
        Ok(re) => re,
        Err(err) => {
            assert!(false, "catalog regex: {err}");
            return BTreeMap::new();
        }
    };
    let mut entries = BTreeMap::new();
    for line in source.lines() {
        if let Some(captures) = line_re.captures(line) {
            let key = captures.get(1).map(|m| m.as_str()).unwrap_or("").to_string();
            let value = captures.get(2).map(|m| m.as_str()).unwrap_or("").to_string();
            entries.insert(key, value);
        }
    }
    entries
}

/// Parse `key = value` lines from a Fluent catalogue, mirroring the Node
/// test's `parseFtl` (only single-line entries are considered).
pub fn parse_ftl(source: &str) -> BTreeMap<String, String> {
    let line_re = match Regex::new(r"^([a-z0-9][a-z0-9-]*)\s*=\s*(.+)$") {
        Ok(re) => re,
        Err(err) => {
            assert!(false, "ftl entry regex: {err}");
            return BTreeMap::new();
        }
    };
    let mut entries = BTreeMap::new();
    for line in source.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if let Some(captures) = line_re.captures(line) {
            let key = captures.get(1).map(|m| m.as_str()).unwrap_or("").to_string();
            let value = captures
                .get(2)
                .map(|m| m.as_str().trim())
                .unwrap_or("")
                .to_string();
            entries.insert(key, value);
        }
    }
    entries
}
