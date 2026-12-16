use serde::Serialize;
use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path};

#[path = "runtimes/classify.rs"]
mod classify;
#[path = "runtimes/detect.rs"]
mod detect;

#[cfg(test)]
#[path = "runtimes/tests.rs"]
mod tests;

#[derive(Debug, Serialize, Clone, PartialEq, Eq)]
pub struct Finding {
    pub path: String,
    pub line: usize,
    pub kind: String,
    pub signature: String,
}

/// Scan the supplied checkout paths. The caller is responsible for obtaining the Git inventory.
pub fn scan(root: &Path, paths: &[String]) -> Result<Vec<Finding>, String> {
    let detector = detect::Detector::new()?;
    let mut findings = Vec::new();
    for path in paths {
        let relative = Path::new(path);
        if path.is_empty()
            || relative
                .components()
                .any(|component| !matches!(component, Component::Normal(_)))
        {
            return Err(format!("invalid tracked path {path:?}"));
        }
        // The guard's literal negative test vectors are data. They deliberately
        // contain commands, shebangs and workflow fragments from both runtimes.
        if path == "scripts/botcheck/src/runtimes/tests.rs" {
            continue;
        }
        let classification = classify::classify(path);
        if classification == classify::FileKind::Other {
            continue;
        }
        let Some(full_path) = regular_checkout_file(root, relative)? else {
            continue;
        };
        if let classify::FileKind::Artifact(language) = classification {
            detector.record(&mut findings, path, 1, language, "artifact", path);
            continue;
        }
        let bytes = fs::read(full_path).map_err(|error| format!("read {path:?}: {error}"))?;
        let Some(content) = decode(&bytes) else {
            continue;
        };
        detector.scan_text(&mut findings, path, classification, &content);
    }
    findings.sort_by(|a, b| {
        (&a.path, a.line, &a.kind, &a.signature).cmp(&(&b.path, b.line, &b.kind, &b.signature))
    });
    findings.dedup();
    Ok(findings)
}

fn regular_checkout_file(
    root: &Path,
    relative: &Path,
) -> Result<Option<std::path::PathBuf>, String> {
    let mut full_path = root.to_path_buf();
    let mut components = relative.components().peekable();
    while let Some(component) = components.next() {
        full_path.push(component.as_os_str());
        let metadata = match fs::symlink_metadata(&full_path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("inspect {relative:?}: {error}")),
        };
        let expected_type = if components.peek().is_some() {
            metadata.is_dir()
        } else {
            metadata.is_file()
        };
        if !expected_type || metadata.file_type().is_symlink() {
            return Ok(None);
        }
    }
    Ok(Some(full_path))
}

fn decode(bytes: &[u8]) -> Option<std::borrow::Cow<'_, str>> {
    if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
        let little_endian = bytes[0] == 0xff;
        let units = bytes[2..].chunks_exact(2);
        if !units.remainder().is_empty() {
            return None;
        }
        let units: Vec<_> = units
            .map(|part| {
                if little_endian {
                    u16::from_le_bytes([part[0], part[1]])
                } else {
                    u16::from_be_bytes([part[0], part[1]])
                }
            })
            .collect();
        return String::from_utf16(&units).ok().map(std::borrow::Cow::Owned);
    }
    let text = std::str::from_utf8(bytes).ok()?;
    Some(std::borrow::Cow::Borrowed(
        text.trim_start_matches('\u{feff}'),
    ))
}
