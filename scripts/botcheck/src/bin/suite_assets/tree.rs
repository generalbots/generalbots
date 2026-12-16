use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub(super) fn files(root: &Path, suffix: &str, ignored_dirs: &[&str]) -> Vec<PathBuf> {
    let mut files = Vec::new();
    collect(root, suffix, ignored_dirs, &mut files);
    files
}

fn collect(root: &Path, suffix: &str, ignored_dirs: &[&str], files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    let mut dirs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            if !ignored_dirs.iter().any(|ignored| name == *ignored) {
                dirs.push(path);
            }
        } else if name.as_encoded_bytes().ends_with(suffix.as_bytes())
            && !(kind.is_symlink() && path.is_dir())
        {
            files.push(path);
        }
    }
    for dir in dirs {
        collect(&dir, suffix, ignored_dirs, files);
    }
}

pub(super) fn read(root: &Path) -> io::Result<String> {
    let bytes = fs::read(root)?;
    let text = match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(error) => omit_invalid_utf8(error.as_bytes()),
    };
    Ok(if text.contains('\r') {
        text.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        text
    })
}

fn omit_invalid_utf8(mut remaining: &[u8]) -> String {
    let mut text = String::with_capacity(remaining.len());
    loop {
        match std::str::from_utf8(remaining) {
            Ok(tail) => {
                text.push_str(tail);
                break;
            }
            Err(error) => {
                let good = error.valid_up_to();
                // valid_up_to guarantees this slice decoded before the invalid sequence.
                if let Ok(prefix) = std::str::from_utf8(&remaining[..good]) {
                    text.push_str(prefix);
                }
                let Some(invalid_len) = error.error_len() else {
                    break;
                };
                remaining = &remaining[good + invalid_len..];
            }
        }
    }
    text
}
