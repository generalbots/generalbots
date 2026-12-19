//! Small path resolution helpers matching Python `Path.resolve()` defaults.

use std::fs;
use std::path::{Component, Path, PathBuf};

fn normalize_lexical(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                result.pop();
            }
            other => result.push(other.as_os_str()),
        }
    }
    result
}

pub fn resolve_path(path: &Path) -> Result<PathBuf, String> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|error| error.to_string())?
            .join(path)
    };
    if let Ok(canonical) = fs::canonicalize(&absolute) {
        return Ok(canonical);
    }
    let components: Vec<Component<'_>> = absolute.components().collect();
    for split in (0..=components.len()).rev() {
        let mut prefix = PathBuf::new();
        for component in &components[..split] {
            prefix.push(component.as_os_str());
        }
        if prefix.as_os_str().is_empty() {
            continue;
        }
        if let Ok(canonical) = fs::canonicalize(&prefix) {
            let mut result = canonical;
            for component in &components[split..] {
                match component {
                    Component::CurDir => {}
                    Component::ParentDir => {
                        result.pop();
                    }
                    Component::Normal(part) => result.push(part),
                    Component::RootDir | Component::Prefix(_) => {}
                }
            }
            return Ok(normalize_lexical(&result));
        }
    }
    Ok(normalize_lexical(&absolute))
}
