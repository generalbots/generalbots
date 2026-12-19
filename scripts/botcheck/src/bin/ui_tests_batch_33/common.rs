//! Shared paths and file helpers for the batch-33 UI test port.

use regex::Regex;
use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};

pub fn repo_root() -> PathBuf {
    if let Ok(root) = env::var("GB_ROOT") {
        if !root.trim().is_empty() {
            return PathBuf::from(root);
        }
    }
    if let Some(manifest) = option_env!("CARGO_MANIFEST_DIR") {
        let candidate = Path::new(manifest).join("..").join("..");
        if candidate.join("botui/ui/suite").is_dir() {
            return candidate;
        }
    }
    if let Ok(cwd) = env::current_dir() {
        let mut cursor: Option<&Path> = Some(cwd.as_path());
        while let Some(dir) = cursor {
            if dir.join("botui/ui/suite").is_dir() {
                return dir.to_path_buf();
            }
            cursor = dir.parent();
        }
    }
    PathBuf::from(".")
}

pub fn suite_root() -> PathBuf {
    repo_root().join("botui/ui/suite")
}

pub fn read_repo(rel: &str) -> String {
    fs::read_to_string(repo_root().join(rel)).unwrap_or_default()
}

pub fn read_suite(rel: &str) -> String {
    fs::read_to_string(suite_root().join(rel)).unwrap_or_default()
}

pub fn read_monitoring(rel: &str) -> String {
    fs::read_to_string(
        repo_root()
            .join("botserver/crates/botmonitoring/src")
            .join(rel),
    )
    .unwrap_or_default()
}

pub fn strip_css_comments(text: &str) -> String {
    match Regex::new(r"(?s)/\*.*?\*/") {
        Ok(re) => re.replace_all(text, "").into_owned(),
        Err(_) => text.to_string(),
    }
}

pub fn normalize_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

pub fn regex(pattern: &str) -> Option<Regex> {
    Regex::new(pattern).ok()
}

pub fn has_re(text: &str, pattern: &str) -> bool {
    match Regex::new(pattern) {
        Ok(re) => re.is_match(text),
        Err(_) => false,
    }
}

pub fn all_re_captures(text: &str, pattern: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    if let Ok(re) = Regex::new(pattern) {
        for caps in re.captures_iter(text) {
            let mut row = Vec::new();
            for index in 1..caps.len() {
                row.push(caps.get(index).map(|m| m.as_str().to_string()).unwrap_or_default());
            }
            rows.push(row);
        }
    }
    rows
}

pub fn slice_chars(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub fn new(stem: &str) -> Result<Self, String> {
        let base = env::temp_dir();
        let pid = std::process::id();
        for attempt in 0..1000u32 {
            let path = base.join(format!("{stem}-{pid}-{attempt}"));
            if !path.exists() {
                fs::create_dir_all(&path).map_err(|error| error.to_string())?;
                return Ok(Self { path });
            }
        }
        Err(format!("could not allocate temp directory for {stem}"))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}
