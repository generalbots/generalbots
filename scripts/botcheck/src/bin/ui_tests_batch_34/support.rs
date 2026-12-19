use regex::Regex;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub fn find_root() -> Result<PathBuf, String> {
    if let Ok(root) = env::var("GB_ROOT") {
        if !root.is_empty() {
            return Ok(PathBuf::from(root));
        }
    }
    let marker = "botui/ui/suite/js/gb-open.js";
    let mut starts: Vec<PathBuf> = Vec::new();
    if let Some(manifest) = option_env!("CARGO_MANIFEST_DIR") {
        let candidate = Path::new(manifest).join("..").join("..");
        if candidate.join(marker).is_file() {
            return Ok(candidate);
        }
    }
    if let Ok(cwd) = env::current_dir() {
        starts.push(cwd);
    }
    if let Ok(exe) = env::current_exe() {
        let mut cursor = exe.parent().map(Path::to_path_buf);
        while let Some(path) = cursor {
            starts.push(path.clone());
            cursor = path.parent().map(Path::to_path_buf);
        }
    }
    for start in starts {
        for dir in start.ancestors() {
            if dir.join(marker).is_file() {
                return Ok(dir.to_path_buf());
            }
        }
    }
    Err(format!("repository root not found (missing {marker})"))
}

pub fn read_rel(root: &Path, rel: &str) -> Result<String, String> {
    let path = root.join(rel);
    fs::read_to_string(&path).map_err(|error| format!("read {rel}: {error}"))
}

pub fn line_count(text: &str) -> usize {
    text.split('\n').count()
}

pub fn regex(pattern: &str) -> Result<Regex, String> {
    Regex::new(pattern).map_err(|error| format!("invalid regex {pattern}: {error}"))
}

pub fn is_match(text: &str, pattern: &str) -> Result<bool, String> {
    Ok(regex(pattern)?.is_match(text))
}

pub fn require(condition: bool, message: impl Into<String>) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(message.into())
    }
}

pub fn present(root: &Path, rel: &str, pattern: &str, label: &str) -> Result<(), String> {
    let text = read_rel(root, rel)?;
    require(
        is_match(&text, pattern)?,
        format!("{label} (missing in {rel})"),
    )
}

pub fn absent(root: &Path, rel: &str, pattern: &str, label: &str) -> Result<(), String> {
    let text = read_rel(root, rel)?;
    if let Some(hit) = regex(pattern)?.find(&text) {
        return Err(format!("{label} (found {} in {rel})", hit.as_str()));
    }
    Ok(())
}

pub fn read_locale_catalog(root: &Path, locale: &str) -> Result<String, String> {
    let dir = root.join("botlib/locales").join(locale);
    let entries = fs::read_dir(&dir).map_err(|error| format!("read_dir {}: {error}", dir.display()))?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("read_dir entry in {}: {error}", dir.display()))?;
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) == Some("ftl") {
            paths.push(path);
        }
    }
    paths.sort();
    let mut out = String::new();
    for path in paths {
        let text = fs::read_to_string(&path)
            .map_err(|error| format!("read {}: {error}", path.display()))?;
        out.push_str(&text);
        out.push('\n');
    }
    Ok(out)
}

pub fn has_ftl_key(catalog: &str, key: &str) -> Result<bool, String> {
    let pattern = format!(r"(?m)^{}\s*=", regex::escape(key));
    is_match(catalog, &pattern)
}

pub const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];
