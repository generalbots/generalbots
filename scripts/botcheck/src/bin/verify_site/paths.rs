use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

pub(super) fn html_pages(dist: &Path) -> io::Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    let mut pending = vec![dist.to_path_buf()];
    while let Some(directory) = pending.pop() {
        match fs::read_dir(&directory) {
            Ok(entries) => {
                for entry in entries {
                    let entry = entry?;
                    let path = entry.path();
                    if entry.file_name().to_string_lossy().ends_with(".html") {
                        paths.push(path.clone());
                    }
                    if entry.file_type()?.is_dir() {
                        pending.push(path);
                    }
                }
            }
            Err(err) if directory == dist && err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => return Err(err),
        }
    }
    paths.sort();
    Ok(paths)
}

fn normalize(path: &Path) -> PathBuf {
    let mut target = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir if target.file_name().is_some() => {
                target.pop();
            }
            Component::ParentDir if target.has_root() => {}
            _ => target.push(part),
        }
    }
    target
}

pub(super) fn resolve(dist: &Path, base: &Path, href: &str) -> Option<PathBuf> {
    let href = href
        .trim_start_matches(|c| c <= ' ')
        .replace(['\r', '\n', '\t'], "");
    // Match urlparse's handling of fragments and scheme/network paths without
    // turning filesystem paths into percent-encoded URLs.
    if href.starts_with('#') || (href.starts_with("//") && !href.starts_with("///")) {
        return None;
    }
    if let Some((scheme, _)) = href.split_once(':') {
        if scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"+-.".contains(&c))
        {
            return None;
        }
    }
    let path = href.split(['#', '?']).next().unwrap_or_default();
    let end = path.rfind('/').map_or(0, |index| index + 1);
    let path = path[end..]
        .find(';')
        .map_or(path, |index| &path[..end + index]);
    if path.is_empty() {
        return None;
    }
    let target = if path.starts_with('/') {
        dist.join(path.trim_start_matches('/'))
    } else {
        let relative = dist.join(base).join(path);
        relative
            .canonicalize()
            .unwrap_or_else(|_| normalize(&relative))
    };
    if path.ends_with('/') || target.extension().is_none_or(|ext| ext.is_empty()) {
        Some(target.join("index.html"))
    } else {
        Some(target)
    }
}
