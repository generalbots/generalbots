use regex::Regex;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub fn root() -> PathBuf {
    if let Ok(value) = env::var("GB_ROOT") {
        if !value.trim().is_empty() {
            let candidate = PathBuf::from(value);
            if candidate.join("botui/ui/suite").is_dir() {
                return candidate;
            }
        }
    }
    let mut starts: Vec<PathBuf> = Vec::new();
    if let Ok(cwd) = env::current_dir() {
        starts.push(cwd);
    }
    if let Ok(exe) = env::current_exe() {
        let mut parent = exe.parent().map(Path::to_path_buf);
        while let Some(dir) = parent {
            starts.push(dir.clone());
            parent = dir.parent().map(Path::to_path_buf);
        }
    }
    for start in starts {
        let mut cursor = Some(start.as_path());
        while let Some(dir) = cursor {
            if dir.join("botui/ui/suite").is_dir() && dir.join("botserver").is_dir() {
                return dir.to_path_buf();
            }
            cursor = dir.parent();
        }
    }
    PathBuf::from(".")
}

pub fn read_file(relative: &str) -> String {
    let path = root().join(relative);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "failed to read {}: {error}", path.display());
            String::new()
        }
    }
}

pub fn suite(relative: &str) -> String {
    read_file(&format!("botui/ui/suite/{relative}"))
}

pub fn server(relative: &str) -> String {
    read_file(&format!("botserver/{relative}"))
}

pub fn has(haystack: &str, needle: &str, why: &str) {
    assert!(
        haystack.contains(needle),
        "expected {why} in source: {needle:?}"
    );
}

pub fn lacks(haystack: &str, needle: &str, why: &str) {
    assert!(
        !haystack.contains(needle),
        "forbidden {why} found in source: {needle:?}"
    );
}

pub fn matches(haystack: &str, pattern: &str, why: &str) {
    let re = match Regex::new(pattern) {
        Ok(re) => re,
        Err(error) => {
            assert!(false, "invalid regex {pattern:?}: {error}");
            return;
        }
    };
    assert!(
        re.is_match(haystack),
        "expected {why}: regex {pattern:?} did not match"
    );
}

pub fn has_ci(haystack: &str, needle: &str, why: &str) {
    assert!(
        haystack.to_ascii_lowercase().contains(&needle.to_ascii_lowercase()),
        "expected {why} (case-insensitive) in source: {needle:?}"
    );
}

pub fn format_rate(rate: f64) -> String {
    if (rate.fract()).abs() < 1e-9 {
        format!("{}", rate as i64)
    } else {
        format!("{rate}")
    }
}

pub fn format_timestamp(iso: &str) -> String {
    match iso.split_once('T') {
        Some((date, rest)) => {
            let time = rest.trim_end_matches('Z');
            format!("{date} {time}")
        }
        None => iso.to_string(),
    }
}
