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

pub fn read_with_probe(rel: &str) -> String {
    if let Ok(probe) = std::env::var("GB_OFFICE_AI_PROBE_ROOT") {
        if !probe.is_empty() {
            let candidate = PathBuf::from(probe).join(rel);
            if candidate.is_file() {
                return match fs::read_to_string(&candidate) {
                    Ok(text) => text,
                    Err(error) => {
                        assert!(false, "{}: {error}", candidate.display());
                        String::new()
                    }
                };
            }
        }
    }
    read(rel)
}

pub fn exists(rel: &str) -> bool {
    repo_root().join(rel).exists()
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
            assert!(false, "{label}: bad regex {pattern}: {error}");
            return;
        }
    };
    assert!(rx.is_match(text), "{label}: missing /{pattern}/");
}

pub fn forbid_match(text: &str, pattern: &str, label: &str) {
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "{label}: bad regex {pattern}: {error}");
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

pub fn span<'a>(text: &'a str, start_marker: &str, end_marker: &str, label: &str) -> &'a str {
    let start = find_index(text, start_marker, label);
    let after = start + start_marker.len();
    let tail = match text.get(after..) {
        Some(value) => value,
        None => {
            assert!(false, "{label}: start boundary is not a char boundary");
            ""
        }
    };
    let end_rel = match tail.find(end_marker) {
        Some(offset) => offset,
        None => {
            assert!(false, "{label}: missing end marker {end_marker:?}");
            0
        }
    };
    let end = after + end_rel;
    if end <= start {
        assert!(false, "{label}: empty source span between {start_marker:?} and {end_marker:?}");
        return "";
    }
    match text.get(start..end) {
        Some(value) => value,
        None => {
            assert!(false, "{label}: span boundary is not a char boundary");
            ""
        }
    }
}

pub fn slice_from<'a>(text: &'a str, marker: &str, label: &str) -> &'a str {
    let at = find_index(text, marker, label);
    match text.get(at..) {
        Some(value) => value,
        None => {
            assert!(false, "{label}: marker boundary is not a char boundary");
            ""
        }
    }
}

pub fn ordered(text: &str, before: &str, after: &str, label: &str) {
    let first = find_index(text, before, label);
    let second = find_index(text, after, label);
    assert!(
        first < second,
        "{label}: ordering regressed :: <{before}> before <{after}>"
    );
}

pub fn ordered_all(text: &str, markers: &[&str], label: &str) {
    let mut last: Option<usize> = None;
    for marker in markers {
        let marker = *marker;
        let at = find_index(text, marker, label);
        if let Some(previous) = last {
            assert!(
                at > previous,
                "{label}: order broken at <{marker}>"
            );
        }
        last = Some(at);
    }
}

pub fn count_matches(text: &str, needle: &str) -> usize {
    text.match_indices(needle).count()
}

pub fn count_regex(text: &str, pattern: &str, label: &str) -> usize {
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "{label}: bad regex {pattern}: {error}");
            return 0;
        }
    };
    rx.find_iter(text).count()
}

pub fn captures_all(text: &str, pattern: &str, label: &str) -> Vec<String> {
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "{label}: bad regex {pattern}: {error}");
            return Vec::new();
        }
    };
    let mut found = Vec::new();
    for captures in rx.captures_iter(text) {
        if let Some(value) = captures.get(1) {
            found.push(value.as_str().to_string());
        }
    }
    found
}

pub fn compact(text: &str) -> String {
    text.chars().filter(|ch| !ch.is_whitespace()).collect()
}

pub fn line_count(text: &str) -> usize {
    let rx = match Regex::new(r"\r?\n") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad newline regex: {error}");
            return 0;
        }
    };
    rx.split(text).count()
}

pub fn locale_catalog(locale: &str, file: &str) -> String {
    read(&format!("botlib/locales/{locale}/{file}"))
}
