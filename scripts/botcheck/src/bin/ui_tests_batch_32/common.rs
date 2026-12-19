use regex::Regex;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub const LOCALES: [&str; 10] = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

pub fn ensure(cond: bool, message: impl Into<String>) -> Result<(), String> {
    if cond {
        Ok(())
    } else {
        Err(message.into())
    }
}

fn has_suite(dir: &Path) -> bool {
    dir.join("botui/ui/suite").is_dir()
}

fn walk_up(mut dir: PathBuf) -> Option<PathBuf> {
    loop {
        if has_suite(&dir) {
            return Some(dir);
        }
        if !dir.pop() {
            return None;
        }
    }
}

pub fn repo_root() -> Result<PathBuf, String> {
    if let Ok(cwd) = env::current_dir() {
        if let Some(root) = walk_up(cwd) {
            return Ok(root);
        }
    }
    if let Some(manifest) = option_env!("CARGO_MANIFEST_DIR") {
        if let Some(root) = walk_up(PathBuf::from(manifest)) {
            return Ok(root);
        }
    }
    let file = Path::new(file!());
    if file.is_relative() {
        if let Ok(cwd) = env::current_dir() {
            let absolute = cwd.join(file);
            if let Some(parent) = absolute.parent() {
                if let Some(root) = walk_up(parent.to_path_buf()) {
                    return Ok(root);
                }
            }
        }
    }
    Err("repository root not found (botui/ui/suite missing)".to_string())
}

pub fn read_repo(rel: &str) -> Result<String, String> {
    let root = repo_root()?;
    let path = root.join(rel);
    fs::read_to_string(&path).map_err(|error| format!("cannot read {}: {error}", path.display()))
}

pub fn read_suite(rel: &str) -> Result<String, String> {
    read_repo(&format!("botui/ui/suite/{rel}"))
}

pub fn re_match(pattern: &str, text: &str) -> Result<bool, String> {
    let regex = Regex::new(pattern).map_err(|error| format!("bad regex {pattern}: {error}"))?;
    Ok(regex.is_match(text))
}

pub fn require_match(pattern: &str, text: &str, message: &str) -> Result<(), String> {
    ensure(re_match(pattern, text)?, message)
}

pub fn require_absent(pattern: &str, text: &str, message: &str) -> Result<(), String> {
    ensure(!re_match(pattern, text)?, message)
}

pub fn locale_text(locale: &str, file: &str) -> Result<String, String> {
    read_repo(&format!("botlib/locales/{locale}/{file}"))
}
