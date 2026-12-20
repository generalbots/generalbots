use std::env;
use std::fs;
use std::path::PathBuf;

pub fn repo_root() -> PathBuf {
    if let Ok(manifest) = env::var("CARGO_MANIFEST_DIR") {
        let root = PathBuf::from(manifest).join("../..");
        if root.join("botui/ui/suite").exists() {
            return root;
        }
    }
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    for candidate in [
        cwd.clone(),
        cwd.join("../.."),
        cwd.join("scripts/botcheck/../.."),
    ] {
        if candidate.join("botui/ui/suite").exists() {
            return candidate;
        }
    }
    cwd
}

pub fn read_source(relative: &str) -> String {
    let path = repo_root().join(relative);
    let result = fs::read_to_string(&path);
    assert!(result.is_ok(), "failed to read {}", path.display());
    result.unwrap_or_default()
}
