use regex::Regex;
use std::fs;
use std::path::PathBuf;

pub fn repo_root() -> PathBuf {
    let mut starts: Vec<PathBuf> = Vec::new();
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        starts.push(PathBuf::from(manifest));
    }
    if let Ok(cwd) = std::env::current_dir() {
        starts.push(cwd);
    }
    for start in &starts {
        let mut dir = start.as_path();
        loop {
            if dir.join("botui/ui/suite").is_dir() {
                return dir.to_path_buf();
            }
            match dir.parent() {
                Some(parent) => dir = parent,
                None => break,
            }
        }
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn root_file(rel: &str) -> String {
    let path = repo_root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => panic!("cannot read {}: {error}", path.display()),
    }
}

pub fn suite_file(rel: &str) -> String {
    root_file(&format!("botui/ui/suite/{rel}"))
}

pub fn check(condition: bool, label: &str) {
    assert!(condition, "FAIL: {label}");
}

pub fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(
        haystack.contains(needle),
        "FAIL: {label}: expected to find {needle:?}"
    );
}

pub fn regex(pattern: &str) -> Regex {
    match Regex::new(pattern) {
        Ok(re) => re,
        Err(error) => panic!("invalid regex {pattern}: {error}"),
    }
}

pub fn regex_match(pattern: &str, text: &str) -> bool {
    regex(pattern).is_match(text)
}

pub fn between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    let start_pos = match text.find(start) {
        Some(pos) => pos + start.len(),
        None => panic!("missing start marker {start:?}"),
    };
    let rest = &text[start_pos..];
    match rest.find(end) {
        Some(end_pos) => &rest[..end_pos],
        None => panic!("missing end marker {end:?}"),
    }
}

pub fn after<'a>(text: &'a str, marker: &str) -> &'a str {
    match text.find(marker) {
        Some(pos) => &text[pos + marker.len()..],
        None => panic!("missing marker {marker:?}"),
    }
}

pub fn translate(key: &str, fallback: Option<&str>, params: &[(&str, &str)]) -> String {
    let mut text = fallback.unwrap_or(key).to_string();
    for (name, value) in params {
        text = text.replace(&format!("{{{name}}}"), value);
        text = text.replace(&format!("{{ ${name} }}"), value);
    }
    text
}

pub fn strip_scripts(html: &str) -> String {
    regex(r"(?s)<script.*?</script>").replace_all(html, "").into_owned()
}
