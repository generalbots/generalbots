use regex::Regex;
use std::fs;
use std::path::PathBuf;

pub fn repo_root() -> PathBuf {
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        let root = PathBuf::from(manifest).join("../..");
        if root.join("botui/ui/suite").is_dir() {
            return root;
        }
    }
    let mut current = match std::env::current_dir() {
        Ok(path) => path,
        Err(_) => PathBuf::from("."),
    };
    loop {
        if current.join("botui/ui/suite").is_dir() {
            return current;
        }
        let parent = current.parent().map(|p| p.to_path_buf());
        match parent {
            Some(path) => current = path,
            None => return PathBuf::from("."),
        }
    }
}

pub fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "{}: {error}", path.display());
            String::new()
        }
    }
}

pub fn suite(rel: &str) -> String {
    read(&format!("botui/ui/suite/{rel}"))
}

pub fn require_text(text: &str, needle: &str, label: &str) {
    assert!(text.contains(needle), "{label}: missing {needle:?}");
}

pub fn forbid_text(text: &str, needle: &str, label: &str) {
    assert!(!text.contains(needle), "{label}: forbidden {needle:?}");
}

pub fn require_match(text: &str, pattern: &str, label: &str) {
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            return;
        }
    };
    assert!(rx.is_match(text), "{label}: missing /{pattern}/");
}

pub fn forbid_match(text: &str, pattern: &str, label: &str) {
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            return;
        }
    };
    assert!(!rx.is_match(text), "{label}: forbidden /{pattern}/");
}

pub fn find_index(text: &str, needle: &str, label: &str) -> usize {
    match text.find(needle) {
        Some(at) => at,
        None => {
            assert!(false, "{label}: missing {needle:?}");
            0
        }
    }
}

pub fn find_after(text: &str, needle: &str, from: usize, label: &str) -> usize {
    if from > text.len() {
        assert!(false, "{label}: offset {from} past end");
        return text.len();
    }
    match text[from..].find(needle) {
        Some(at) => from + at,
        None => {
            assert!(false, "{label}: missing {needle:?} after {from}");
            from
        }
    }
}

pub fn between<'a>(text: &'a str, start: &str, end: &str, label: &str) -> &'a str {
    let start_at = find_index(text, start, label);
    let after_start = start_at + start.len();
    if after_start > text.len() {
        assert!(false, "{label}: start marker outside text");
        return "";
    }
    let end_at = find_after(text, end, after_start, label);
    let span = &text[start_at..end_at];
    assert!(!span.is_empty(), "{label}: empty source span");
    span
}

pub fn ordered(span: &str, before: &str, after: &str, label: &str) {
    let first = find_index(span, before, label);
    let second = find_index(span, after, label);
    assert!(
        first < second,
        "{label}: expected {before:?} before {after:?}"
    );
}

pub fn count_matches(text: &str, needle: &str) -> usize {
    text.match_indices(needle).count()
}

pub fn window(text: &str, start: usize, max_len: usize) -> &str {
    let mut end = start.saturating_add(max_len).min(text.len());
    while end > start && !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[start..end]
}

pub fn walk_rs(rel_dir: &str) -> Vec<String> {
    let mut found = Vec::new();
    walk_into(rel_dir, &mut found);
    found
}

fn walk_into(rel_dir: &str, found: &mut Vec<String>) {
    let dir = repo_root().join(rel_dir);
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    let mut names: Vec<String> = entries
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .collect();
    names.sort();
    for name in names {
        let rel = format!("{rel_dir}/{name}");
        let full = repo_root().join(&rel);
        let meta = match fs::metadata(&full) {
            Ok(meta) => meta,
            Err(_) => continue,
        };
        if meta.is_dir() {
            walk_into(&rel, found);
        } else if name.ends_with(".rs") {
            found.push(rel);
        }
    }
}
