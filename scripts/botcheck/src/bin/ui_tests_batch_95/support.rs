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

pub fn count_matches(text: &str, needle: &str) -> usize {
    text.match_indices(needle).count()
}

pub fn locale_catalog(locale: &str, file: &str) -> String {
    read(&format!("botlib/locales/{locale}/{file}"))
}

pub fn substitute(text: &str, params: &[(&str, &str)]) -> String {
    let mut out = text.to_string();
    for (name, value) in params {
        let pattern = format!(r"\{{\s*\$?{}\s*\}}", regex::escape(name));
        let rx = match Regex::new(&pattern) {
            Ok(rx) => rx,
            Err(error) => {
                assert!(false, "bad placeholder regex {pattern}: {error}");
                continue;
            }
        };
        out = rx.replace_all(&out, *value).to_string();
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct FocusMove {
    pub action: &'static str,
    pub index: usize,
    pub key: String,
}

pub fn focus_move(
    keys: &[&str],
    current: Option<&str>,
    key: &str,
    shift: bool,
) -> FocusMove {
    if key == "Escape" {
        return FocusMove { action: "close", index: 0, key: String::new() };
    }
    if key != "Tab" || keys.is_empty() {
        return FocusMove { action: "none", index: 0, key: String::new() };
    }
    let found = match current {
        Some(cur) => keys.iter().position(|candidate| *candidate == cur),
        None => None,
    };
    let index = match found {
        Some(index) => {
            if shift {
                (index + keys.len() - 1) % keys.len()
            } else {
                (index + 1) % keys.len()
            }
        }
        None => {
            if shift {
                keys.len() - 1
            } else {
                0
            }
        }
    };
    FocusMove { action: "focus", index, key: keys[index].to_string() }
}

pub const LOCALES: &[&str] = &[
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];
