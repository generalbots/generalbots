use regex::Regex;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

pub fn repo_root() -> PathBuf {
    if let Ok(cwd) = std::env::current_dir() {
        for dir in cwd.ancestors() {
            if dir.join("botui/ui/suite").is_dir() && dir.join("scripts/botcheck").is_dir() {
                return dir.to_path_buf();
            }
        }
    }
    if let Some(manifest) = option_env!("CARGO_MANIFEST_DIR") {
        let path = PathBuf::from(manifest);
        for dir in path.ancestors() {
            if dir.join("botui/ui/suite").is_dir() {
                return dir.to_path_buf();
            }
        }
    }
    PathBuf::from(".")
}

pub fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "cannot read {}: {error}", path.display());
            String::new()
        }
    }
}

pub fn suite(rel: &str) -> String {
    read(&format!("botui/ui/suite/{rel}"))
}

pub fn compile(pattern: &str) -> Regex {
    match Regex::new(pattern) {
        Ok(re) => re,
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            match Regex::new("") {
                Ok(re) => re,
                Err(_) => loop {},
            }
        }
    }
}

pub fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(
        haystack.contains(needle),
        "{label}: missing `{needle}`"
    );
}

pub fn matches(haystack: &str, pattern: &str, label: &str) -> bool {
    let re = compile(pattern);
    let found = re.is_match(haystack);
    assert!(found, "{label}: pattern {pattern} did not match");
    found
}

pub fn assert_regex(haystack: &str, pattern: &str, label: &str) {
    let _ = matches(haystack, pattern, label);
}

pub fn order(haystack: &str, first: &str, second: &str, label: &str) {
    let a = haystack.find(first);
    let b = haystack.find(second);
    match (a, b) {
        (Some(left), Some(right)) => assert!(
            left < right,
            "{label}: `{first}` must precede `{second}` ({left} !< {right})"
        ),
        _ => assert!(
            false,
            "{label}: order operands missing (first={}, second={})",
            a.is_some(),
            b.is_some()
        ),
    }
}

pub fn squash(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn first_capture(pattern: &str, haystack: &str) -> Option<String> {
    let re = compile(pattern);
    re.captures(haystack)
        .and_then(|caps| caps.get(1))
        .map(|m| m.as_str().to_string())
}

pub fn extract_between(haystack: &str, start: &str, end: &str) -> Option<String> {
    let at = haystack.find(start)?;
    let rest = &haystack[at..];
    let stop = rest.find(end)?;
    Some(rest[..stop + end.len()].to_string())
}

pub fn english_catalog() -> HashMap<String, String> {
    let dir = repo_root().join("botlib/locales/en");
    let mut catalog = HashMap::new();
    let line_re = compile(r"^([A-Za-z0-9_.-]+)\s*=\s*(.*)$");
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(error) => {
            assert!(false, "cannot list {}: {error}", dir.display());
            return catalog;
        }
    };
    let mut names: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| {
            path.extension()
                .map(|ext| ext.to_string_lossy() == "ftl")
                .unwrap_or(false)
        })
        .collect();
    names.sort();
    for path in names {
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => {
                assert!(false, "cannot read {}: {error}", path.display());
                continue;
            }
        };
        for line in text.lines() {
            if let Some(caps) = line_re.captures(line) {
                let key = caps.get(1).map(|m| m.as_str()).unwrap_or("").to_string();
                let value = caps.get(2).map(|m| m.as_str()).unwrap_or("").to_string();
                if !key.is_empty() {
                    catalog.insert(key, value);
                }
            }
        }
    }
    catalog
}

pub fn interpolate(template: &str, params: &[(&str, String)]) -> String {
    let mut text = template.to_string();
    for (name, value) in params {
        let name = *name;
        text = text.replace(&format!("{{{name}}}"), value.as_str());
        let spaced = compile(&format!(r"\{{\s*\$?{}\s*\}}", regex::escape(name)));
        text = spaced.replace_all(&text, value.as_str()).into_owned();
    }
    text
}

pub fn json_str(value: &serde_json::Value) -> String {
    match serde_json::to_string(value) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "json encode failed: {error}");
            String::new()
        }
    }
}
