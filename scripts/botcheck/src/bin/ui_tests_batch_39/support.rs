use regex::Regex;
use std::fs;
use std::path::PathBuf;

pub fn repo_root() -> PathBuf {
    if let Ok(root) = std::env::var("GB_ROOT") {
        if !root.trim().is_empty() {
            return PathBuf::from(root);
        }
    }
    if let Some(manifest) = option_env!("CARGO_MANIFEST_DIR") {
        let candidate = PathBuf::from(manifest).join("..").join("..");
        if candidate.join("botui/ui/suite").is_dir() {
            return candidate;
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        let mut cursor = Some(cwd.as_path());
        while let Some(dir) = cursor {
            if dir.join("botui/ui/suite").is_dir() {
                return dir.to_path_buf();
            }
            cursor = dir.parent();
        }
    }
    PathBuf::from(".")
}

pub fn read_repo(rel: &str) -> String {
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
    read_repo(&format!("botui/ui/suite/{rel}"))
}

pub fn regex(pattern: &str) -> Regex {
    match Regex::new(pattern) {
        Ok(regex) => regex,
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            loop {}
        }
    }
}

pub fn matches(text: &str, pattern: &str) -> bool {
    regex(pattern).is_match(text)
}

pub fn require_contains(text: &str, needle: &str, label: &str) {
    assert!(text.contains(needle), "{label}: missing {needle:?}");
}

pub fn synthetic_doc(pages: usize) -> String {
    let mut parts = Vec::new();
    for page in 0..pages {
        parts.push(format!("<h1>Page {} heading</h1>", page + 1));
        for line in 1..=9 {
            parts.push(format!(
                "<p>page {} paragraph {} report quarter figure appendix summary baseline</p>",
                page + 1,
                line
            ));
        }
        if page + 1 < pages {
            parts.push(r#"<div class="docs-page-break"></div>"#.to_string());
        }
    }
    parts.join("")
}

pub fn occurrences(text: &str, needle: &str) -> usize {
    if needle.is_empty() {
        return 0;
    }
    let mut count = 0;
    let mut at = 0;
    while let Some(found) = text[at..].find(needle) {
        count += 1;
        at += found + needle.len();
    }
    count
}

pub fn block_source<'a>(source: &'a str, header: &str) -> &'a str {
    let start = match source.find(header) {
        Some(index) => index,
        None => return "",
    };
    let rest = &source[start..];
    match rest.find("\n}") {
        Some(end) => &rest[..end + 2],
        None => rest,
    }
}
