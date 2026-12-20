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

pub fn regex_is_match(text: &str, pattern: &str, label: &str) -> bool {
    match Regex::new(pattern) {
        Ok(rx) => rx.is_match(text),
        Err(error) => {
            assert!(false, "{label}: bad regex {pattern}: {error}");
            false
        }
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

pub fn line_count(text: &str) -> usize {
    text.matches('\n').count() + 1
}

fn visit(
    dir: &Path,
    rel_root: &str,
    prefix: &str,
    suffix: &str,
    out: &mut Vec<String>,
) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let rel = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        let path = entry.path();
        if path.is_dir() {
            if matches!(
                name.as_str(),
                "tests" | "target" | "node_modules" | "vendor" | ".git"
            ) {
                continue;
            }
            visit(&path, rel_root, &rel, suffix, out);
        } else if path.is_file() && (suffix.is_empty() || name.ends_with(suffix)) {
            out.push(format!("{rel_root}/{rel}"));
        }
    }
}

pub fn walk_suffix(rel_root: &str, suffix: &str) -> Vec<String> {
    let root = repo_root().join(rel_root);
    let mut out = Vec::new();
    if root.is_dir() {
        visit(&root, rel_root, "", suffix, &mut out);
    }
    out.sort();
    out
}

pub fn sheet_js_files() -> Vec<String> {
    walk_suffix("botui/ui/suite/sheet", ".js")
}
