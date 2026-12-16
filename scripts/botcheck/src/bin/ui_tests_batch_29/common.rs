use regex::Regex;
use std::path::PathBuf;

/// Locate the repository root from either Cargo's manifest directory or the
/// current working directory, walking up until the suite UI tree is found.
pub fn repo_root() -> PathBuf {
    let mut starts: Vec<PathBuf> = Vec::new();
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        starts.push(PathBuf::from(manifest));
    }
    if let Ok(cwd) = std::env::current_dir() {
        starts.push(cwd);
    }
    for start in &starts {
        let mut dir = start.as_path();
        loop {
            if dir.join("botui/ui/suite").is_dir() {
                return dir.to_path_buf();
            }
            match dir.parent() {
                Some(parent) => dir = parent,
                None => break,
            }
        }
    }
    PathBuf::from(".")
}

pub fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => panic!("failed to read {}: {error}", path.display()),
    }
}

pub fn check(condition: bool, label: &str) {
    assert!(condition, "{label}");
}

pub fn regex_match(pattern: &str, text: &str) -> bool {
    match Regex::new(pattern) {
        Ok(regex) => regex.is_match(text),
        Err(error) => panic!("invalid regex {pattern:?}: {error}"),
    }
}

pub fn regex_replace_all(pattern: &str, text: &str, replacement: &str) -> String {
    match Regex::new(pattern) {
        Ok(regex) => regex.replace_all(text, replacement).into_owned(),
        Err(error) => panic!("invalid regex {pattern:?}: {error}"),
    }
}

/// Mirror JS `text.split(start)[1].split(end)[0]` with an explicit failure
/// when either marker is missing.
pub fn between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    let start_pos = match text.find(start) {
        Some(pos) => pos + start.len(),
        None => panic!("missing start marker {start:?}"),
    };
    let rest = &text[start_pos..];
    match rest.find(end) {
        Some(end_pos) => &rest[..end_pos],
        None => panic!("missing end marker {end:?}"),
    }
}

pub fn after<'a>(text: &'a str, marker: &str) -> &'a str {
    match text.find(marker) {
        Some(pos) => &text[pos + marker.len()..],
        None => panic!("missing marker {marker:?}"),
    }
}

pub fn find_pos(text: &str, needle: &str) -> usize {
    match text.find(needle) {
        Some(pos) => pos,
        None => panic!("missing needle {needle:?}"),
    }
}
