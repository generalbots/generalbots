use std::fs;
use std::path::PathBuf;

pub fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn root_file(rel: &str) -> String {
    let path = repo_root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "cannot read {}: {error}", path.display());
            String::new()
        }
    }
}

pub fn suite_file(rel: &str) -> String {
    let path = repo_root().join("botui/ui/suite").join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "cannot read {}: {error}", path.display());
            String::new()
        }
    }
}

pub fn regex(pattern: &str) -> regex::Regex {
    match regex::Regex::new(pattern) {
        Ok(re) => re,
        Err(error) => {
            assert!(false, "invalid regex {pattern}: {error}");
            match regex::Regex::new("") {
                Ok(re) => re,
                Err(_) => loop {},
            }
        }
    }
}

pub fn check(condition: bool, label: &str) {
    assert!(condition, "FAIL: {label}");
}

pub fn translate(key: &str, fallback: Option<&str>, params: &[(&str, &str)]) -> String {
    let mut text = fallback.unwrap_or(key).to_string();
    for (name, value) in params {
        text = text.replace(&format!("{{{name}}}"), value);
        text = text.replace(&format!("{{ ${name} }}"), value);
    }
    text
}
