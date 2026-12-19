use std::fs;
use std::path::{Path, PathBuf};

pub(crate) fn repo_root() -> PathBuf {
    if let Some(manifest) = option_env!("CARGO_MANIFEST_DIR") {
        let candidate = Path::new(manifest).join("../..");
        if candidate.join("botui/ui/suite").is_dir() {
            return candidate;
        }
    }
    let mut cursor = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    loop {
        if cursor.join("botui/ui/suite").is_dir() && cursor.join("scripts/botcheck").is_dir() {
            return cursor;
        }
        if !cursor.pop() {
            return PathBuf::from(".");
        }
    }
}

pub(crate) fn root() -> PathBuf {
    repo_root()
}

pub(crate) fn read(rel: &str) -> String {
    let path = root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "read {}: {error}", path.display());
            String::new()
        }
    }
}

pub(crate) fn between(source: &str, start: &str, end: &str) -> String {
    let Some(at) = source.find(start) else {
        return String::new();
    };
    let from = at + start.len();
    match source[from..].find(end) {
        Some(offset) => source[at..from + offset].to_string(),
        None => source[at..].to_string(),
    }
}

pub(crate) fn ordered(source: &str, markers: &[&str], label: &str) {
    let mut previous: Option<usize> = None;
    for marker in markers {
        let at = source.find(marker);
        assert!(at.is_some(), "{label} contains {marker}");
        let position = match at {
            Some(value) => value,
            None => continue,
        };
        if let Some(before) = previous {
            assert!(position > before, "{label} orders {marker}");
        }
        previous = Some(position);
    }
}
