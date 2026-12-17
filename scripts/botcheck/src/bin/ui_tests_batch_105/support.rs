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

pub fn require_file(rel: &str, needle: &str, label: &str) {
    let src = read(rel);
    require_text(&src, needle, label);
}

pub fn count_matches(text: &str, needle: &str) -> usize {
    text.match_indices(needle).count()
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

pub fn from<'a>(text: &'a str, marker: &str, label: &str) -> &'a str {
    match text.find(marker) {
        Some(at) => match text.get(at..) {
            Some(rest) => rest,
            None => "",
        },
        None => {
            assert!(false, "{label}: missing {marker:?}");
            ""
        }
    }
}

pub fn slice_between(text: &str, start_marker: &str, end_marker: &str, label: &str) -> String {
    let start = find_index(text, start_marker, label);
    let search_from = start + start_marker.len();
    let end = match text
        .get(search_from..)
        .and_then(|rest| rest.find(end_marker))
    {
        Some(offset) => search_from + offset,
        None => {
            assert!(
                false,
                "{label}: missing end marker {end_marker:?} after {start_marker:?}"
            );
            search_from
        }
    };
    let span = match text.get(start..end) {
        Some(part) => part.to_string(),
        None => String::new(),
    };
    assert!(
        !span.is_empty(),
        "{label}: empty source span between {start_marker:?} and {end_marker:?}"
    );
    span
}

pub fn between(rel: &str, start_marker: &str, end_marker: &str) -> String {
    let src = read(rel);
    slice_between(&src, start_marker, end_marker, rel)
}

pub fn ordered(span: &str, markers: &[&str], what: &str) {
    let mut last: Option<usize> = None;
    for marker in markers {
        let at = find_index(span, marker, what);
        if let Some(previous) = last {
            assert!(
                at > previous,
                "{what}: order broken at {marker:?} :: {at} <= {previous}"
            );
        }
        last = Some(at);
    }
}

pub fn absent(span: &str, tokens: &[&str], what: &str) {
    for token in tokens {
        assert!(
            !span.contains(token),
            "{what}: must not contain {token:?} :: <{}>",
            span.chars().take(200).collect::<String>()
        );
    }
}
