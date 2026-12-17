use regex::Regex;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScanCounts {
    pub rs_files: usize,
    pub tests: usize,
    pub tokio_tests: usize,
    pub ignored: usize,
    pub files_with_tests: usize,
}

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

fn cached_regex(pattern: &str) -> Result<Regex, regex::Error> {
    static CACHE: OnceLock<Mutex<HashMap<String, Regex>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(found) = guard.get(pattern) {
            return Ok(found.clone());
        }
    }
    let compiled = Regex::new(pattern)?;
    if let Ok(mut guard) = cache.lock() {
        guard.insert(pattern.to_string(), compiled.clone());
    }
    Ok(compiled)
}

pub fn require_match(text: &str, pattern: &str, label: &str) {
    let rx = match cached_regex(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            return;
        }
    };
    assert!(rx.is_match(text), "{label}: missing /{pattern}/");
}

pub fn forbid_match(text: &str, pattern: &str, label: &str) {
    let rx = match cached_regex(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            return;
        }
    };
    assert!(!rx.is_match(text), "{label}: forbidden /{pattern}/");
}

pub fn regex_is_match(text: &str, pattern: &str, label: &str) -> bool {
    match cached_regex(pattern) {
        Ok(rx) => rx.is_match(text),
        Err(error) => {
            assert!(false, "{label}: bad regex {pattern}: {error}");
            false
        }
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

pub fn count_regex(text: &str, pattern: &str, label: &str) -> usize {
    let rx = match cached_regex(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "{label}: bad regex {pattern}: {error}");
            return 0;
        }
    };
    rx.find_iter(text).count()
}

pub fn line_count(text: &str) -> usize {
    text.matches('\n').count() + 1
}

pub fn find_line(rel: &str, needle: &str) -> usize {
    let text = read(rel);
    for (index, line) in text.lines().enumerate() {
        if line.contains(needle) {
            return index + 1;
        }
    }
    0
}

fn visit(dir: &Path, rel_root: &str, prefix: &str, out: &mut Vec<String>) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let rel = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        let path = entry.path();
        if path.is_dir() {
            if matches!(name.as_str(), "target" | "work" | "node_modules") {
                continue;
            }
            visit(&path, rel_root, &rel, out);
        } else if path.is_file() && name.ends_with(".rs") {
            out.push(format!("{rel_root}/{rel}"));
        }
    }
}

pub fn walk_rs(rel_root: &str) -> Vec<String> {
    let root = repo_root().join(rel_root);
    let mut out = Vec::new();
    if root.is_dir() {
        visit(&root, rel_root, "", &mut out);
    }
    out.sort();
    out
}

pub fn crate_names() -> Vec<String> {
    let crates_dir = repo_root().join("botserver/crates");
    let mut names = Vec::new();
    if let Ok(entries) = fs::read_dir(&crates_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            if !path.join("Cargo.toml").is_file() {
                continue;
            }
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    names.sort();
    names.push("botserver".to_string());
    names.push("bottest".to_string());
    names
}

fn count_or_zero(text: &str, pattern: &str, label: &str) -> usize {
    match cached_regex(pattern) {
        Ok(rx) => rx.find_iter(text).count(),
        Err(error) => {
            assert!(false, "{label}: bad regex {pattern}: {error}");
            0
        }
    }
}

pub fn scan_dir(rel_dir: &str) -> ScanCounts {
    let test_attr = r"#\s*\[\s*(?:tokio\s*::\s*)?test\b";
    let tokio_attr = r"#\s*\[\s*tokio\s*::\s*test\b";
    let ignore_attr = r"#\s*\[\s*ignore\b";
    let files = walk_rs(rel_dir);
    let mut counts = ScanCounts {
        rs_files: files.len(),
        ..ScanCounts::default()
    };
    for rel in files {
        let path = repo_root().join(&rel);
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(_) => continue,
        };
        let found = count_or_zero(&text, test_attr, &rel);
        counts.tests += found;
        counts.tokio_tests += count_or_zero(&text, tokio_attr, &rel);
        counts.ignored += count_or_zero(&text, ignore_attr, &rel);
        if found > 0 {
            counts.files_with_tests += 1;
        }
    }
    counts
}

pub fn parse_exemptions() -> Vec<String> {
    let text = read("botserver/test-exemptions.toml");
    let rx = match Regex::new(r#"(?m)^\s*crate\s*=\s*"([^"]+)""#) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad exemption regex: {error}");
            return Vec::new();
        }
    };
    let mut crates: Vec<String> = rx
        .captures_iter(&text)
        .filter_map(|caps| caps.get(1).map(|m| m.as_str().to_string()))
        .collect();
    crates.sort();
    crates
}

pub fn basename(rel: &str) -> String {
    match rel.rsplit('/').next() {
        Some(name) => name.to_string(),
        None => rel.to_string(),
    }
}

pub fn per_crate_counts(crates: &[String]) -> BTreeMap<String, ScanCounts> {
    let mut out = BTreeMap::new();
    for name in crates {
        let dir = if name == "botserver" {
            "botserver".to_string()
        } else if name == "bottest" {
            "bottest".to_string()
        } else {
            format!("botserver/crates/{name}")
        };
        out.insert(name.clone(), scan_dir(&dir));
    }
    out
}
