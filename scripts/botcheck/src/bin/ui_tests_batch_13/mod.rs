use std::path::{Path, PathBuf};

mod mini_dom;
mod shared_link_timer;
mod sheet_boot;
mod sheet_modules;
mod sheet_sort;
mod sheet_sort_ui;
mod suggestion_authority;
mod test_entry_paths;

/// Locate the repository root without relying on the process working dir.
pub fn repo_root() -> PathBuf {
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        let start = PathBuf::from(manifest);
        if let Some(root) = find_root(&start) {
            return root;
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        if let Some(root) = find_root(&cwd) {
            return root;
        }
        return cwd;
    }
    PathBuf::from(".")
}

fn find_root(start: &Path) -> Option<PathBuf> {
    let mut cursor = Some(start);
    while let Some(dir) = cursor {
        if dir.join("botui").join("package.json").is_file() {
            return Some(dir.to_path_buf());
        }
        cursor = dir.parent();
    }
    None
}

pub fn read_repo(rel: &str) -> Result<String, String> {
    let path = repo_root().join(rel);
    std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

pub fn read_bytes_repo(rel: &str) -> Result<Vec<u8>, String> {
    let path = repo_root().join(rel);
    std::fs::read(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}
