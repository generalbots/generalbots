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

pub fn require_text(text: &str, needle: &str, label: &str) {
    assert!(text.contains(needle), "{label}: missing {needle:?}");
}

pub fn forbid_text(text: &str, needle: &str, label: &str) {
    assert!(!text.contains(needle), "{label}: forbidden {needle:?}");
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

pub fn between(text: &str, start: &str, end: &str, label: &str) -> String {
    let start_at = find_index(text, start, label);
    let after_start = start_at + start.len();
    let tail = match text.get(after_start..) {
        Some(value) => value,
        None => {
            assert!(false, "{label}: start boundary is not a char boundary");
            ""
        }
    };
    let end_rel = match tail.find(end) {
        Some(at) => at,
        None => {
            assert!(false, "{label}: missing end marker <{end}>");
            0
        }
    };
    let end_at = after_start + end_rel;
    assert!(
        end_at > start_at,
        "{label}: empty source span between <{start}> and <{end}>"
    );
    match text.get(start_at..end_at) {
        Some(value) => value.to_string(),
        None => {
            assert!(false, "{label}: span boundary is not a char boundary");
            String::new()
        }
    }
}

pub fn slice_from(text: &str, marker: &str, label: &str) -> String {
    let at = find_index(text, marker, label);
    match text.get(at..) {
        Some(value) => value.to_string(),
        None => {
            assert!(false, "{label}: marker boundary is not a char boundary");
            String::new()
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

pub fn sequence(text: &str, markers: &[&str], label: &str) {
    let mut last: Option<usize> = None;
    for marker in markers {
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
