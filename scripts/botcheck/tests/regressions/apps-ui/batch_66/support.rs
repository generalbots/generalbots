use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};

pub const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

pub fn repo_root() -> PathBuf {
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        let candidate = PathBuf::from(manifest).join("../..");
        if candidate.join("botui/ui/suite").is_dir() {
            return candidate;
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

pub fn read_rel(root: &Path, rel: &str) -> Result<String, String> {
    let path = root.join(rel);
    fs::read_to_string(&path).map_err(|error| format!("cannot read {}: {error}", path.display()))
}

pub fn suite(root: &Path, rel: &str) -> Result<String, String> {
    read_rel(root, &format!("botui/ui/suite/{rel}"))
}

pub fn regex(pattern: &str) -> Result<Regex, String> {
    Regex::new(pattern).map_err(|error| format!("bad regex {pattern}: {error}"))
}

pub fn check(condition: bool, label: &str) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(label.to_string())
    }
}

pub fn check_eq<T: PartialEq + std::fmt::Debug>(
    actual: T,
    expected: T,
    label: &str,
) -> Result<(), String> {
    if actual == expected {
        Ok(())
    } else {
        Err(format!("{label}: actual={actual:?} expected={expected:?}"))
    }
}

pub fn require_match(text: &str, pattern: &str, label: &str) -> Result<(), String> {
    let re = regex(pattern)?;
    check(re.is_match(text), &format!("{label}: missing /{pattern}/"))
}

pub fn require_text(text: &str, needle: &str, label: &str) -> Result<(), String> {
    check(text.contains(needle), &format!("{label}: missing {needle:?}"))
}

pub fn require_absent(text: &str, pattern: &str, label: &str) -> Result<(), String> {
    let re = regex(pattern)?;
    check(
        !re.is_match(text),
        &format!("{label}: unexpected /{pattern}/"),
    )
}

pub fn require_locale_key(root: &Path, rel_template: &str, key: &str) -> Result<(), String> {
    for locale in LOCALES {
        let rel = rel_template.replace("{locale}", locale);
        let catalog = read_rel(root, &rel)?;
        let needle = format!("{key} =");
        if !catalog.contains(&needle) {
            return Err(format!("{locale} misses {key} in {rel}"));
        }
    }
    Ok(())
}

pub fn strip_comments(source: &str) -> Result<String, String> {
    let re = regex(r"(?s)/\*.*?\*/")?;
    Ok(re.replace_all(source, "").into_owned())
}

pub fn count_matches(text: &str, pattern: &str) -> Result<usize, String> {
    let re = regex(pattern)?;
    Ok(re.find_iter(text).count())
}
