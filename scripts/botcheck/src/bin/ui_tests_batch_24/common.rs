use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub fn find_root() -> PathBuf {
    if let Ok(root) = env::var("GB_ROOT") {
        if !root.is_empty() {
            return PathBuf::from(root);
        }
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(cwd) = env::current_dir() {
        candidates.push(cwd);
    }
    if let Ok(exe) = env::current_exe() {
        let mut parent = exe.parent().map(Path::to_path_buf);
        while let Some(path) = parent {
            candidates.push(path.clone());
            parent = path.parent().map(Path::to_path_buf);
        }
    }
    for candidate in candidates {
        let mut cursor: Option<&Path> = Some(candidate.as_path());
        while let Some(dir) = cursor {
            if dir.join("botui/ui/suite").is_dir() && dir.join("scripts/botcheck").is_dir() {
                return dir.to_path_buf();
            }
            cursor = dir.parent();
        }
    }
    env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn read_repo(root: &Path, rel: &str) -> String {
    fs::read_to_string(root.join(rel))
        .unwrap_or_else(|error| panic!("could not read {rel}: {error}"))
}

pub fn read_suite(root: &Path, rel: &str) -> String {
    read_repo(root, &format!("botui/ui/suite/{rel}"))
}

pub fn must(text: &str, needle: &str, message: &str) {
    assert!(
        text.contains(needle),
        "{message}: missing {needle:?}"
    );
}

pub fn must_all(text: &str, needles: &[&str], message: &str) {
    for needle in needles {
        must(text, needle, message);
    }
}
