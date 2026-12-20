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
    let mut current = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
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
        Err(error) => {
            assert!(false, "{}: {error}", path.display());
            String::new()
        }
    }
}

pub fn suite(rel: &str) -> String {
    read(&format!("botui/ui/suite/{rel}"))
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

pub fn require_match(text: &str, pattern: &str, label: &str) {
    assert!(matches(text, pattern), "{label}: missing /{pattern}/");
}

pub fn require_text(text: &str, needle: &str, label: &str) {
    assert!(text.contains(needle), "{label}: missing {needle:?}");
}

pub fn require_absent(text: &str, pattern: &str, label: &str) {
    assert!(!matches(text, pattern), "{label}: unexpected /{pattern}/");
}

pub fn between(source: &str, start: &str, end: &str) -> String {
    let Some(at) = source.find(start) else {
        return String::new();
    };
    match source[at + start.len()..].find(end) {
        Some(offset) => source[at..at + start.len() + offset + end.len()].to_string(),
        None => source[at..].to_string(),
    }
}

pub fn composer_form() -> String {
    let html = suite("partials/chat.html");
    let Some(start) = html.find("<form class=\"input-container chat-composer\"") else {
        assert!(false, "shipped composer form is present");
        return String::new();
    };
    let Some(offset) = html[start..].find("</form>") else {
        assert!(false, "composer form closes");
        return String::new();
    };
    let end = start + offset + "</form>".len();
    html[start..end].to_string()
}

pub fn composer_and_sheet_fragment() -> String {
    let html = suite("partials/chat.html");
    let Some(start) = html.find("<form class=\"input-container chat-composer\"") else {
        assert!(false, "shipped composer form is present");
        return String::new();
    };
    let Some(end) = html.find("<div class=\"entity-card-tooltip\"") else {
        assert!(false, "intake sheet boundary is present");
        return String::new();
    };
    assert!(end > start, "shipped composer and intake sheet are present");
    html[start..end].to_string()
}
