//! Paths and small repository helpers for the BotBook SVG generator.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub fn root() -> &'static Path {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| {
        let raw = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        raw.canonicalize().unwrap_or(raw)
    })
}

pub fn botbook() -> PathBuf {
    root().join("botbook")
}

pub fn book() -> PathBuf {
    botbook().join("src")
}

pub fn assets() -> PathBuf {
    book().join("assets")
}

pub fn suite_assets() -> PathBuf {
    assets().join("suite")
}

pub fn suite_ui() -> PathBuf {
    root().join("botui").join("ui").join("suite")
}

pub fn locales() -> PathBuf {
    root()
        .join("botlib")
        .join("locales")
        .join("en")
}

pub fn registry() -> PathBuf {
    root()
        .join("botserver")
        .join("src")
        .join("apps")
        .join("registry")
}

pub fn prefix_map() -> PathBuf {
    root()
        .join("botserver")
        .join("src")
        .join("core")
        .join("bot")
        .join("endpoint_prefix_map.rs")
}

pub fn crates() -> PathBuf {
    root().join("botserver").join("crates")
}

pub fn tokens_css() -> PathBuf {
    suite_ui().join("identity").join("tokens.css")
}

pub fn to_posix(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

pub fn rel(path: &Path) -> String {
    let resolved = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    match resolved.strip_prefix(root()) {
        Ok(rest) => to_posix(rest),
        Err(_) => to_posix(path),
    }
}

pub fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Recursively collect files under `dir` matching `extension`, sorted by path.
pub fn walk_ext(dir: &Path, extension: &str) -> Vec<PathBuf> {
    fn visit(dir: &Path, extension: &str, out: &mut Vec<PathBuf>) {
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(_) => return,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                visit(&path, extension, out);
            } else if path.extension().and_then(|value| value.to_str()) == Some(extension) {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    if dir.is_dir() {
        visit(dir, extension, &mut out);
    }
    out.sort();
    out
}
