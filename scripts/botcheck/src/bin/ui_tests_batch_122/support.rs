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

pub fn require_all(text: &str, needles: &[&str], label: &str) {
    for needle in needles {
        require_text(text, needle, label);
    }
}

pub fn ordered_all(text: &str, needles: &[&str], label: &str) {
    let mut previous = 0usize;
    for (index, needle) in needles.iter().enumerate() {
        let at = find_index(text, needle, label);
        if index > 0 {
            assert!(
                at >= previous,
                "{label}: {needle:?} must appear after the previous marker"
            );
        }
        previous = at.saturating_add(needle.len());
    }
}

pub fn assert_close(actual: f64, expected: f64, tolerance: f64, label: &str) {
    assert!(actual.is_finite(), "{label}: expected finite, got {actual}");
    let delta = (actual - expected).abs();
    assert!(
        delta <= tolerance,
        "{label}: expected {expected}, got {actual} (delta {delta})"
    );
}
