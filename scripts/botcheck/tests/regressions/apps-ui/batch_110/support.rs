use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};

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
    read_path(&repo_root().join(rel))
}

pub fn read_path(path: &Path) -> String {
    match fs::read_to_string(path) {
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

pub fn find_index(text: &str, needle: &str, label: &str) -> usize {
    match text.find(needle) {
        Some(at) => at,
        None => {
            assert!(false, "{label}: missing {needle:?}");
            0
        }
    }
}

pub fn count_matches(text: &str, needle: &str) -> usize {
    text.match_indices(needle).count()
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

pub fn span<'a>(text: &'a str, start: &str, end: &str, label: &str) -> &'a str {
    let start_at = find_index(text, start, label);
    let rest = &text[start_at + start.len()..];
    let end_at = match rest.find(end) {
        Some(offset) => start_at + start.len() + offset,
        None => {
            assert!(false, "{label}: missing end marker {end:?}");
            return "";
        }
    };
    assert!(
        end_at > start_at,
        "{label}: empty span between {start:?} and {end:?}"
    );
    &text[start_at..end_at]
}

pub fn ordered(text: &str, markers: &[&str], label: &str) {
    let mut last: Option<usize> = None;
    for marker in markers {
        let at = match text.find(marker) {
            Some(at) => at,
            None => {
                assert!(false, "{label}: missing {marker:?}");
                return;
            }
        };
        if let Some(previous) = last {
            assert!(
                at > previous,
                "{label}: order broken at {marker:?} ({at} <= {previous})"
            );
        }
        last = Some(at);
    }
}

pub fn no_layout(text: &str, label: &str) {
    const LAYOUT: &[&str] = &[
        "getComputedStyle",
        "getBoundingClientRect",
        "offsetWidth",
        "offsetHeight",
        "offsetTop",
        "scrollTop",
        "scrollHeight",
        "clientHeight",
        "clientWidth",
        "innerText",
    ];
    for read in LAYOUT {
        assert!(
            !text.contains(*read),
            "{label} must not force layout: <{read}>"
        );
    }
}

pub fn line_containing<'a>(text: &'a str, needle: &str, label: &str) -> &'a str {
    for line in text.lines() {
        if line.contains(needle) {
            return line;
        }
    }
    assert!(false, "{label}: missing line with <{needle}>");
    ""
}

pub fn list_dir_paths(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => {
            assert!(false, "{}: {error}", dir.display());
            return out;
        }
    };
    for entry in entries {
        if let Ok(entry) = entry {
            out.push(entry.path());
        }
    }
    out.sort();
    out
}

pub fn collect_html_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => {
            assert!(false, "{}: {error}", dir.display());
            return;
        }
    };
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                assert!(false, "{}: {error}", dir.display());
                continue;
            }
        };
        let path = entry.path();
        let metadata = match fs::metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) => {
                assert!(false, "{}: {error}", path.display());
                continue;
            }
        };
        if metadata.is_dir() {
            collect_html_files(&path, out);
        } else {
            let is_html = match path.file_name().and_then(|name| name.to_str()) {
                Some(name) => name.ends_with(".html"),
                None => false,
            };
            if is_html {
                out.push(path);
            }
        }
    }
}

pub fn list_html_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    collect_html_files(dir, &mut out);
    out.sort();
    out
}
