use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) fn repo_root() -> PathBuf {
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        let root = PathBuf::from(manifest).join("../..");
        if root.join("botserver/src/apps/registry").is_dir() {
            return root;
        }
    }
    let mut current = match std::env::current_dir() {
        Ok(path) => path,
        Err(_) => PathBuf::from("."),
    };
    loop {
        if current.join("botserver/src/apps/registry").is_dir() {
            return current;
        }
        match current.parent() {
            Some(parent) => current = parent.to_path_buf(),
            None => return PathBuf::from("."),
        }
    }
}

pub(crate) fn read(root: &Path, rel: &str, problems: &mut Vec<String>) -> String {
    let path = root.join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            problems.push(format!("{rel}: {error}"));
            String::new()
        }
    }
}

pub(crate) fn require(
    text: &str,
    needles: &[&str],
    file: &str,
    problems: &mut Vec<String>,
) {
    for needle in needles {
        if !text.contains(needle) {
            problems.push(format!("{file}: missing {needle:?}"));
        }
    }
}

pub(crate) fn forbid(
    text: &str,
    needles: &[&str],
    file: &str,
    problems: &mut Vec<String>,
) {
    for needle in needles {
        if text.contains(needle) {
            problems.push(format!("{file}: forbidden {needle:?}"));
        }
    }
}

fn matching_brace(source: &str, open: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;
    let mut index = open;
    while index < bytes.len() {
        let ch = bytes[index];
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == b'\\' {
                escaped = true;
            } else if ch == b'"' {
                in_string = false;
            }
            index += 1;
            continue;
        }
        match ch {
            b'"' => in_string = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
        index += 1;
    }
    None
}

pub(crate) fn field(block: &str, key: &str) -> Option<String> {
    let marker = format!("{key}:");
    let start = block.find(marker.as_str())? + marker.len();
    let rest = &block[start..];
    let quote = rest.find('"')?;
    let tail = &rest[quote + 1..];
    let end = tail.find('"')?;
    Some(tail[..end].to_string())
}

pub(crate) fn registry_apps(
    root: &Path,
    files: &[&str],
    problems: &mut Vec<String>,
) -> BTreeMap<String, (String, String)> {
    let mut apps = BTreeMap::new();
    for rel in files {
        let source = read(root, rel, problems);
        let mut cursor = 0usize;
        while let Some(found) = source[cursor..].find("AppSpec {") {
            let open = cursor + found + "AppSpec {".len() - 1;
            let close = match matching_brace(&source, open) {
                Some(value) => value,
                None => break,
            };
            let block = &source[open + 1..close];
            if let Some(id) = field(block, "id") {
                let category = field(block, "category").unwrap_or_default();
                let url = field(block, "url").unwrap_or_default();
                apps.insert(id, (category, url));
            }
            cursor = close + 1;
        }
    }
    apps
}
