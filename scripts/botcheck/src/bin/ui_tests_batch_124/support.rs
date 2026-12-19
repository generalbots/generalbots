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

fn compile(pattern: &str) -> Option<Regex> {
    match Regex::new(pattern) {
        Ok(rx) => Some(rx),
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            None
        }
    }
}

pub fn require_match(text: &str, pattern: &str, label: &str) {
    match compile(pattern) {
        Some(rx) => assert!(rx.is_match(text), "{label}: missing /{pattern}/"),
        None => assert!(false, "{label}: bad regex /{pattern}/"),
    }
}

pub fn forbid_match(text: &str, pattern: &str, label: &str) {
    match compile(pattern) {
        Some(rx) => assert!(!rx.is_match(text), "{label}: forbidden /{pattern}/"),
        None => assert!(false, "{label}: bad regex /{pattern}/"),
    }
}

pub fn count_matches(text: &str, needle: &str) -> usize {
    text.match_indices(needle).count()
}

pub fn count_regex(text: &str, pattern: &str) -> usize {
    match compile(pattern) {
        Some(rx) => rx.find_iter(text).count(),
        None => 0,
    }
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

pub fn slice_after<'a>(text: &'a str, needle: &str, chars: usize, label: &str) -> &'a str {
    let at = find_index(text, needle, label);
    match text.get(at..) {
        Some(rest) => match rest.char_indices().nth(chars) {
            Some((end, _)) => match rest.get(..end) {
                Some(slice) => slice,
                None => rest,
            },
            None => rest,
        },
        None => "",
    }
}

pub fn line_count(text: &str) -> usize {
    text.split('\n').count()
}

fn visit(
    dir: &Path,
    prefix: &str,
    suffix: &str,
    rel_root: &str,
    out: &mut Vec<String>,
) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    let mut items: Vec<_> = entries.filter_map(|entry| entry.ok()).collect();
    items.sort_by_key(|entry| entry.file_name());
    for entry in items {
        let name = entry.file_name().to_string_lossy().to_string();
        let rel = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        let file_type = match entry.file_type() {
            Ok(kind) => kind,
            Err(_) => continue,
        };
        if file_type.is_dir() {
            if matches!(
                name.as_str(),
                "tests" | "target" | "node_modules" | "vendor" | ".git"
            ) {
                continue;
            }
            visit(&entry.path(), &rel, suffix, rel_root, out);
        } else if file_type.is_file()
            && (suffix.is_empty() || name.ends_with(suffix))
        {
            out.push(format!("{rel_root}/{rel}"));
        }
    }
}

pub fn walk(rel_root: &str, suffix: &str) -> Vec<String> {
    let mut out = Vec::new();
    visit(
        &repo_root().join(rel_root),
        "",
        suffix,
        rel_root,
        &mut out,
    );
    out.sort();
    out
}

pub fn rust_files() -> Vec<String> {
    let mut out = walk("botserver/crates/botsheet", ".rs");
    out.extend(walk("botserver/crates/botsheet-core", ".rs"));
    out.sort();
    out
}

pub fn sheet_js_files() -> Vec<String> {
    walk("botui/ui/suite/sheet", ".js")
}

pub fn files_matching(files: &[String], pattern: &str) -> Vec<String> {
    let rx = match compile(pattern) {
        Some(rx) => rx,
        None => return Vec::new(),
    };
    files
        .iter()
        .filter(|rel| rx.is_match(&read(rel)))
        .cloned()
        .collect()
}

pub fn count_in_files(files: &[String], pattern: &str) -> usize {
    files
        .iter()
        .map(|rel| count_regex(&read(rel), pattern))
        .sum()
}

pub fn contains_all(text: &str, needles: &[&str], label: &str) {
    for needle in needles {
        require_text(text, needle, label);
    }
}

pub fn contains_none(text: &str, needles: &[&str], label: &str) {
    for needle in needles {
        forbid_text(text, needle, label);
    }
}
