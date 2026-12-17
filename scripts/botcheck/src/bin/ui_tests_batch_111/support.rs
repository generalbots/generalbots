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

pub fn span(text: &str, start_marker: &str, end_marker: &str) -> String {
    let start = find_index(text, start_marker, "span start marker");
    let search_from = start + start_marker.len();
    let end_rel = match text[search_from..].find(end_marker) {
        Some(at) => at,
        None => {
            assert!(false, "missing end marker <{end_marker}>");
            return String::new();
        }
    };
    let end = search_from + end_rel;
    assert!(
        end > start,
        "empty span between <{start_marker}> and <{end_marker}>"
    );
    text[start..end].to_string()
}

pub fn count_matches(text: &str, needle: &str) -> usize {
    text.match_indices(needle).count()
}

pub fn line_count(text: &str) -> usize {
    text.split('\n').count()
}

pub fn code_only_lines(text: &str) -> String {
    text.split('\n')
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<&str>>()
        .join("\n")
}

pub fn code_only_strip_block_comments(text: &str) -> String {
    let stripped = match Regex::new(r"(?s)/\*.*?\*/") {
        Ok(rx) => rx.replace_all(text, "").to_string(),
        Err(error) => {
            assert!(false, "bad block comment regex: {error}");
            text.to_string()
        }
    };
    code_only_lines(&stripped)
}

pub fn locale_has_key(locale: &str, key: &str) -> bool {
    let dir = repo_root().join("botlib/locales").join(locale);
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(error) => {
            assert!(false, "{}: {error}", dir.display());
            return false;
        }
    };
    let mut names: Vec<String> = entries
        .filter_map(|entry| match entry {
            Ok(entry) => entry.file_name().into_string().ok(),
            Err(_) => None,
        })
        .filter(|name| name.ends_with(".ftl"))
        .collect();
    names.sort();
    let mut all = String::new();
    for name in names {
        all.push_str(&read(&format!("botlib/locales/{locale}/{name}")));
        all.push('\n');
    }
    let pattern = format!(r"(?m)^{}\s*=", regex::escape(key));
    match Regex::new(&pattern) {
        Ok(rx) => rx.is_match(&all),
        Err(error) => {
            assert!(false, "bad locale key regex {pattern}: {error}");
            false
        }
    }
}

pub const LOCALES_EIGHT: &[&str] = &[
    "en", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];
