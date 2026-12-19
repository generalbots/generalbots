use regex::Regex;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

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

pub fn require_text(text: &str, needle: &str, label: &str) {
    assert!(text.contains(needle), "{label}: missing {needle:?}");
}

pub fn forbid_text(text: &str, needle: &str, label: &str) {
    assert!(!text.contains(needle), "{label}: forbidden {needle:?}");
}

pub fn require_match(text: &str, pattern: &str, label: &str) {
    match Regex::new(pattern) {
        Ok(rx) => assert!(rx.is_match(text), "{label}: missing /{pattern}/"),
        Err(error) => assert!(false, "{label}: bad regex {pattern}: {error}"),
    }
}

pub fn forbid_match(text: &str, pattern: &str, label: &str) {
    match Regex::new(pattern) {
        Ok(rx) => assert!(!rx.is_match(text), "{label}: forbidden /{pattern}/"),
        Err(error) => assert!(false, "{label}: bad regex {pattern}: {error}"),
    }
}

#[derive(Clone, Default)]
pub struct TagCounts {
    pub scripts: usize,
    pub script_src: usize,
    pub inline_script: usize,
    pub defer_async: usize,
    pub blocking_script_src: usize,
    pub stylesheet: usize,
    pub media_link: usize,
    pub media_script: usize,
    pub hashed_css: usize,
    pub versioned_css: usize,
    pub script_srcs: Vec<String>,
    pub stylesheet_hrefs: Vec<String>,
    pub media_attrs: Vec<String>,
}

impl TagCounts {
    pub fn add(&mut self, other: &TagCounts) {
        self.scripts += other.scripts;
        self.script_src += other.script_src;
        self.inline_script += other.inline_script;
        self.defer_async += other.defer_async;
        self.blocking_script_src += other.blocking_script_src;
        self.stylesheet += other.stylesheet;
        self.media_link += other.media_link;
        self.media_script += other.media_script;
        self.hashed_css += other.hashed_css;
        self.versioned_css += other.versioned_css;
        self.script_srcs.extend(other.script_srcs.iter().cloned());
        self.stylesheet_hrefs.extend(other.stylesheet_hrefs.iter().cloned());
        self.media_attrs.extend(other.media_attrs.iter().cloned());
    }
}

fn compile_cache() -> &'static Mutex<HashMap<String, Regex>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Regex>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn compile(pattern: &str, label: &str) -> Regex {
    if let Ok(cache) = compile_cache().lock() {
        if let Some(cached) = cache.get(pattern) {
            return cached.clone();
        }
    }
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(error) => panic!("bad {label}: {error}"),
    };
    if let Ok(mut cache) = compile_cache().lock() {
        cache.insert(pattern.to_string(), rx.clone());
    }
    rx
}

fn parse_attrs(tag_text: &str) -> BTreeMap<String, String> {
    let mut attrs = BTreeMap::new();
    let attr_re = compile(
        r#"([A-Za-z_:][-A-Za-z0-9_:.]*)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))"#,
        "attr parser",
    );
    for cap in attr_re.captures_iter(tag_text) {
        let name = match cap.get(1) {
            Some(value) => value.as_str().to_ascii_lowercase(),
            None => continue,
        };
        let value = if let Some(value) = cap.get(2) {
            value.as_str()
        } else if let Some(value) = cap.get(3) {
            value.as_str()
        } else if let Some(value) = cap.get(4) {
            value.as_str()
        } else {
            ""
        };
        attrs.insert(name, value.to_string());
    }
    let bool_re = compile(r"(?i)(?:^|\s)(defer|async)\b", "bool attr parser");
    for cap in bool_re.captures_iter(tag_text) {
        if let Some(value) = cap.get(1) {
            let key = value.as_str().to_ascii_lowercase();
            if !attrs.contains_key(&key) {
                attrs.insert(key, String::new());
            }
        }
    }
    attrs
}

fn is_stylesheet(attrs: &BTreeMap<String, String>) -> bool {
    match attrs.get("rel") {
        Some(rel) => rel
            .to_ascii_lowercase()
            .split_whitespace()
            .any(|part| part == "stylesheet"),
        None => false,
    }
}

pub fn measure_html(text: &str) -> TagCounts {
    let mut counts = TagCounts::default();
    let script_re = compile(r"(?i)<script\b([^>]*)>", "script tag parser");
    for cap in script_re.captures_iter(text) {
        let tag = match cap.get(1) {
            Some(value) => value.as_str(),
            None => "",
        };
        let attrs = parse_attrs(tag);
        counts.scripts += 1;
        if let Some(media) = attrs.get("media") {
            counts.media_script += 1;
            counts.media_attrs.push(media.clone());
        }
        match attrs.get("src") {
            Some(src) => {
                counts.script_src += 1;
                counts.script_srcs.push(src.clone());
                if attrs.contains_key("defer") || attrs.contains_key("async") {
                    counts.defer_async += 1;
                } else {
                    counts.blocking_script_src += 1;
                }
            }
            None => {
                counts.inline_script += 1;
            }
        }
    }
    let link_re = compile(r"(?i)<link\b([^>]*)>", "link tag parser");
    let hashed_re = compile(
        r"(?i)\.[0-9a-f]{8,}(?:\.[0-9a-f]{8,})?\.css$",
        "hashed css parser",
    );
    for cap in link_re.captures_iter(text) {
        let tag = match cap.get(1) {
            Some(value) => value.as_str(),
            None => "",
        };
        let attrs = parse_attrs(tag);
        if !is_stylesheet(&attrs) {
            continue;
        }
        counts.stylesheet += 1;
        let href = match attrs.get("href") {
            Some(value) => value.clone(),
            None => String::new(),
        };
        counts.stylesheet_hrefs.push(href.clone());
        if let Some(media) = attrs.get("media") {
            counts.media_link += 1;
            counts.media_attrs.push(media.clone());
        }
        let before_query = match href.split('?').next() {
            Some(value) => value,
            None => "",
        };
        let base = match before_query.split('#').next() {
            Some(value) => value,
            None => "",
        };
        if hashed_re.is_match(base) {
            counts.hashed_css += 1;
        }
        if href.contains("?v=") {
            counts.versioned_css += 1;
        }
    }
    counts
}

fn collect_html(dir: &Path, prefix: &str, out: &mut Vec<String>) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    let mut names: Vec<(String, PathBuf, bool)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let is_dir = match entry.file_type() {
            Ok(kind) => kind.is_dir(),
            Err(_) => path.is_dir(),
        };
        names.push((name, path, is_dir));
    }
    names.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, path, is_dir) in names {
        if is_dir {
            if name == "tests" {
                continue;
            }
            let rel = if prefix.is_empty() {
                name.clone()
            } else {
                format!("{prefix}/{name}")
            };
            collect_html(&path, &rel, out);
        } else if name.to_ascii_lowercase().ends_with(".html") {
            let rel = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            };
            out.push(rel);
        }
    }
}

pub fn list_html_files() -> Vec<String> {
    let suite_dir = repo_root().join("botui/ui/suite");
    let mut out = Vec::new();
    collect_html(&suite_dir, "", &mut out);
    out.sort();
    out
}

pub fn html_files_excluding_tests() -> Vec<String> {
    list_html_files()
        .into_iter()
        .filter(|rel| !rel.starts_with("tests/") && !rel.contains("/tests/"))
        .collect()
}

pub fn measure_all() -> (Vec<String>, BTreeMap<String, TagCounts>, TagCounts) {
    let files = html_files_excluding_tests();
    let mut per_file = BTreeMap::new();
    let mut total = TagCounts::default();
    for rel in &files {
        let text = suite(rel);
        let counts = measure_html(&text);
        total.add(&counts);
        per_file.insert(rel.clone(), counts);
    }
    (files, per_file, total)
}

pub fn distinct_count(values: &[String]) -> usize {
    let mut seen: HashSet<&str> = HashSet::new();
    for value in values {
        seen.insert(value.as_str());
    }
    seen.len()
}
