use regex::Regex;
use std::collections::BTreeMap;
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

pub fn suite(rel: &str) -> String {
    read(&format!("botui/ui/suite/{rel}"))
}

pub fn regex(pattern: &str) -> Regex {
    match Regex::new(pattern) {
        Ok(compiled) => compiled,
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

pub fn require_locale_key(rel_template: &str, key: &str) {
    for locale in LOCALES {
        let path = rel_template.replace("{locale}", locale);
        let catalog = read(&path);
        let pattern = format!("(?m)^{} = .+", regex::escape(key));
        assert!(
            matches(&catalog, &pattern),
            "{locale} is missing {key} in {path}"
        );
    }
}

pub fn strip_css_comments(css: &str) -> String {
    regex(r"/\*[\s\S]*?\*/").replace_all(css, "").into_owned()
}

pub fn parse_ftl(rel: &str) -> BTreeMap<String, String> {
    let source = read(rel);
    let mut table = BTreeMap::new();
    let line_re = regex(r"^([a-z0-9-]+)\s*=\s*(.*)$");
    for line in source.split('\n') {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(captures) = line_re.captures(trimmed) {
            let key = match captures.get(1) {
                Some(m) => m.as_str().to_string(),
                None => String::new(),
            };
            let value = match captures.get(2) {
                Some(m) => m.as_str().to_string(),
                None => String::new(),
            };
            if !key.is_empty() {
                table.insert(key, value);
            }
        }
    }
    table
}

pub fn with_params(text: &str, params: &[(&str, &str)]) -> String {
    let mut value = text.to_string();
    for (name, replacement) in params {
        value = value.replace(&format!("{{{name}}}"), replacement);
    }
    value
}

pub fn slice_between<'a>(text: &'a str, start_marker: &str, end_marker: &str) -> Option<&'a str> {
    let start = text.find(start_marker)?;
    let rest = &text[start..];
    let end = rest.find(end_marker)?;
    rest.get(..end)
}

pub fn radio_regex_count(text: &str, pattern: &str) -> usize {
    regex(pattern).find_iter(text).count()
}
