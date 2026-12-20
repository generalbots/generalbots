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

pub fn exists(rel: &str) -> bool {
    repo_root().join(rel).exists()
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

pub fn find_after(text: &str, start: usize, needle: &str, label: &str) -> usize {
    let rest = match text.get(start..) {
        Some(rest) => rest,
        None => {
            assert!(false, "{label}: offset {start} is past the source end");
            return start;
        }
    };
    match rest.find(needle) {
        Some(offset) => start + offset,
        None => {
            assert!(false, "{label}: missing {needle:?} after offset {start}");
            start
        }
    }
}

pub fn span<'a>(text: &'a str, start_marker: &str, end_marker: &str, label: &str) -> &'a str {
    let start = find_index(text, start_marker, label);
    let search_from = start + start_marker.len();
    let rest = match text.get(search_from..) {
        Some(rest) => rest,
        None => {
            assert!(false, "{label}: start marker {start_marker:?} runs past the source end");
            return &text[0..0];
        }
    };
    let end_rel = match rest.find(end_marker) {
        Some(at) => at,
        None => {
            assert!(false, "{label}: missing end marker {end_marker:?}");
            return &text[0..0];
        }
    };
    let end = search_from + end_rel;
    assert!(end > start, "{label}: empty span between markers");
    &text[start..end]
}

pub fn count_matches(text: &str, needle: &str) -> usize {
    text.match_indices(needle).count()
}

pub fn line_count(text: &str) -> usize {
    text.split('\n').count()
}

pub fn code_only(src: &str) -> String {
    let stripped = match Regex::new(r"(?s)/\*.*?\*/") {
        Ok(rx) => rx.replace_all(src, "").to_string(),
        Err(error) => {
            assert!(false, "bad block comment regex: {error}");
            src.to_string()
        }
    };
    stripped
        .split('\n')
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<&str>>()
        .join("\n")
}

pub fn find_line(rel: &str, pattern: &str) -> usize {
    let text = read(rel);
    assert!(!text.is_empty(), "evidence file missing: {rel}");
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            return 0;
        }
    };
    for (index, line) in text.split('\n').enumerate() {
        let clean = line.trim_end_matches('\r');
        if rx.is_match(clean) {
            return index + 1;
        }
    }
    assert!(false, "evidence anchor not found in {rel} for /{pattern}/");
    0
}

pub fn app_root(app_id: &str) -> Option<&'static str> {
    match app_id {
        "Docs" => Some("botui/ui/suite/docs/modules"),
        "Sheets" => Some("botui/ui/suite/sheet"),
        "Slides" => Some("botui/ui/suite/slides/modules"),
        _ => None,
    }
}

pub fn scan_app_js(app_id: &str, pattern: &str) -> usize {
    let root = match app_root(app_id) {
        Some(root) => root,
        None => return 0,
    };
    let dir = repo_root().join(root);
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(error) => {
            assert!(false, "{}: {error}", dir.display());
            return 0;
        }
    };
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            return 0;
        }
    };
    let mut names: Vec<String> = Vec::new();
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => continue,
        };
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.ends_with(".js") {
            names.push(name);
        }
    }
    names.sort();
    let mut count = 0usize;
    for name in names {
        let path = dir.join(&name);
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(_) => continue,
        };
        count += text
            .split('\n')
            .filter(|line| rx.is_match(line.trim_end_matches('\r')))
            .count();
    }
    count
}
