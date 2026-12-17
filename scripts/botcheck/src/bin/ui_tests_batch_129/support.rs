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

pub fn module(rel: &str) -> String {
    suite(&format!("slides/modules/{rel}"))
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

pub fn require_all(text: &str, needles: &[&str], label: &str) {
    for needle in needles {
        require_text(text, needle, label);
    }
}

pub fn forbid_all(text: &str, needles: &[&str], label: &str) {
    for needle in needles {
        forbid_text(text, needle, label);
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

pub fn capture(text: &str, pattern: &str, label: &str) -> String {
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            return String::new();
        }
    };
    match rx.captures(text) {
        Some(caps) => match caps.get(1) {
            Some(value) => value.as_str().to_string(),
            None => {
                assert!(false, "{label}: pattern /{pattern}/ has no capture");
                String::new()
            }
        },
        None => {
            assert!(false, "{label}: missing /{pattern}/");
            String::new()
        }
    }
}

pub fn slides_module_names() -> Vec<String> {
    let dir = repo_root().join("botui/ui/suite/slides/modules");
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(error) => {
            assert!(false, "{}: {error}", dir.display());
            return Vec::new();
        }
    };
    let mut names: Vec<String> = entries
        .filter_map(|entry| match entry {
            Ok(item) => match item.file_name().into_string() {
                Ok(name) => Some(name),
                Err(_) => None,
            },
            Err(_) => None,
        })
        .filter(|name| name.ends_with(".js"))
        .collect();
    names.sort();
    names
}

pub fn all_slides_js() -> String {
    let parts: Vec<String> = slides_module_names()
        .iter()
        .map(|name| module(name))
        .collect();
    parts.join("\n")
}
