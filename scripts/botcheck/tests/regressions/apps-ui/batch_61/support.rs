use regex::Regex;
use std::fs;
use std::path::PathBuf;

pub const LOCALES: &[&str] = &[
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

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
        match current.parent() {
            Some(parent) => current = parent.to_path_buf(),
            None => break,
        }
    }
    PathBuf::from(".")
}

pub fn read(rel: &str) -> Result<String, String> {
    let path = repo_root().join(rel);
    fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))
}

pub fn suite(rel: &str) -> Result<String, String> {
    read(&format!("botui/ui/suite/{rel}"))
}

pub fn regex(pattern: &str) -> Result<Regex, String> {
    Regex::new(pattern).map_err(|error| format!("invalid regex {pattern}: {error}"))
}

pub fn matches(text: &str, pattern: &str) -> Result<bool, String> {
    Ok(regex(pattern)?.is_match(text))
}

pub fn require_match(text: &str, pattern: &str, label: &str) -> Result<(), String> {
    if matches(text, pattern)? {
        Ok(())
    } else {
        Err(format!("{label}: missing /{pattern}/"))
    }
}

pub fn require_text(text: &str, needle: &str, label: &str) -> Result<(), String> {
    if text.contains(needle) {
        Ok(())
    } else {
        Err(format!("{label}: missing {needle:?}"))
    }
}

pub fn require_absent(text: &str, pattern: &str, label: &str) -> Result<(), String> {
    if matches(text, pattern)? {
        Err(format!("{label}: forbidden /{pattern}/"))
    } else {
        Ok(())
    }
}

pub fn require_locale_key(rel_template: &str, key: &str) -> Result<(), String> {
    for locale in LOCALES {
        let path = rel_template.replace("{locale}", locale);
        let catalog = read(&path)?;
        if !catalog.contains(&format!("{key} =")) {
            return Err(format!("{locale} misses {key} in {path}"));
        }
    }
    Ok(())
}
