use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;

static ROOT: OnceLock<PathBuf> = OnceLock::new();

pub fn repo_root() -> &'static PathBuf {
    ROOT.get_or_init(|| {
        if let Ok(root) = env::var("GB_ROOT") {
            if !root.is_empty() {
                return PathBuf::from(root);
            }
        }
        if let Ok(mut dir) = env::current_dir() {
            loop {
                if dir.join("botui/ui/suite").is_dir() {
                    return dir;
                }
                if !dir.pop() {
                    break;
                }
            }
        }
        env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
    })
}

pub fn read_repo(relative: &str) -> String {
    match fs::read_to_string(repo_root().join(relative)) {
        Ok(text) => text,
        Err(_) => String::new(),
    }
}
