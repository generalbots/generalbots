use regex::Regex;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub fn root() -> PathBuf {
    if let Ok(value) = env::var("GB_ROOT") {
        if !value.is_empty() {
            return PathBuf::from(value);
        }
    }
    if let Ok(cwd) = env::current_dir() {
        let mut cursor: Option<&Path> = Some(cwd.as_path());
        while let Some(dir) = cursor {
            if dir.join("botui/ui/suite").is_dir() {
                return dir.to_path_buf();
            }
            cursor = dir.parent();
        }
    }
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or(manifest)
}

pub fn repo_file(relative: &str) -> String {
    let path = root().join(relative);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "cannot read {}: {error}", path.display());
            String::new()
        }
    }
}

pub fn suite_file(relative: &str) -> String {
    repo_file(&format!("botui/ui/suite/{relative}"))
}

pub fn regex(pattern: &str) -> Regex {
    match Regex::new(pattern) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "invalid regex {pattern}: {error}");
            Regex::new("a^").unwrap_or_else(|_| loop {})
        }
    }
}

pub fn check(condition: bool, label: &str) {
    assert!(condition, "FAIL: {label}");
}

pub fn translate(key: &str, fallback: Option<&str>, params: &[(&str, &str)]) -> String {
    let mut text = fallback.unwrap_or(key).to_string();
    for (name, value) in params {
        for pattern in [
            format!("{{${name}}}"),
            format!("{{ ${name} }}"),
            format!("{{{name}}}"),
            format!("{{ {name} }}"),
        ] {
            text = text.replace(&pattern, value);
        }
    }
    text
}

/// Minimal attribute extractor for literal HTML tags used by the ports.
pub fn tag_attributes(tag: &str) -> Vec<(String, String)> {
    let re = regex(r#"([a-zA-Z0-9:_-]+)="([^"]*)""#);
    re.captures_iter(tag)
        .filter_map(|caps| {
            let name = caps.get(1)?.as_str().to_string();
            let value = caps.get(2)?.as_str().to_string();
            Some((name, value))
        })
        .collect()
}

pub fn attr<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}
