use regex::Regex;
use std::fs;
use std::path::PathBuf;

pub const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

pub fn repo_root() -> PathBuf {
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        let path = PathBuf::from(manifest);
        if let Some(root) = path.parent().and_then(|parent| parent.parent()) {
            if root.join("botui/ui/suite").is_dir() {
                return root.to_path_buf();
            }
        }
    }
    let mut current = match std::env::current_dir() {
        Ok(dir) => dir,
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

pub fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(_) => String::new(),
    }
}

pub fn suite(rel: &str) -> String {
    read(&format!("botui/ui/suite/{rel}"))
}

pub fn matches(text: &str, pattern: &str) -> bool {
    match Regex::new(pattern) {
        Ok(regex) => regex.is_match(text),
        Err(_) => false,
    }
}

pub fn require_text(text: &str, needle: &str, label: &str) {
    assert!(
        text.contains(needle),
        "{label}: missing {needle:?}"
    );
}

pub fn require_match(text: &str, pattern: &str, label: &str) {
    assert!(matches(text, pattern), "{label}: missing /{pattern}/");
}

pub fn require_absent(text: &str, pattern: &str, label: &str) {
    assert!(!matches(text, pattern), "{label}: unexpected /{pattern}/");
}

pub fn require_locale_key(rel_template: &str, key: &str) {
    for locale in LOCALES {
        let path = rel_template.replace("{locale}", locale);
        let catalog = read(&path);
        require_text(
            &catalog,
            &format!("\n{key} = "),
            &format!("{locale} carries {key} in {path}"),
        );
    }
}

pub fn require_locale_regex(rel_template: &str, pattern: &str, label: &str) {
    for locale in LOCALES {
        let path = rel_template.replace("{locale}", locale);
        let catalog = read(&path);
        require_match(&catalog, pattern, &format!("{locale} {label} in {path}"));
    }
}
