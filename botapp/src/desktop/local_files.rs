//! Selected local files for Desktop Edition file associations (#4179).
//!
//! The webview may only read files the operating system (launch request, file
//! association, or native picker) handed to this process. Paths are tracked in
//! [`ApprovedLocalFiles`], protected secret paths are refused, formats come
//! from the shared catalog, and the bytes are returned to the page for an
//! explicit import/open confirmation — never uploaded automatically.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::Serialize;
use tauri::State;

use super::associations::{format_for_path, Format};

const MAX_LOCAL_FILE_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Default)]
pub struct ApprovedLocalFiles {
    paths: Mutex<BTreeSet<PathBuf>>,
}

impl ApprovedLocalFiles {
    pub fn approve(&self, path: &Path) {
        let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let Ok(mut paths) = self.paths.lock() else {
            return;
        };
        if paths.len() >= 64 {
            paths.clear();
        }
        paths.insert(canonical);
    }

    pub fn is_approved(&self, path: &Path) -> bool {
        let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        self.paths
            .lock()
            .map(|paths| paths.contains(&canonical))
            .unwrap_or(false)
    }

    pub fn forget(&self, path: &Path) {
        let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if let Ok(mut paths) = self.paths.lock() {
            paths.remove(&canonical);
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct LocalFilePayload {
    pub name: String,
    pub path: String,
    pub directory: String,
    pub extension: String,
    pub mime: String,
    pub uti: String,
    pub family: String,
    pub target_app: String,
    pub capability: String,
    pub size: u64,
    pub encoding: String,
    pub content: String,
    pub save_destination: String,
    pub requires_import_confirmation: bool,
    pub lossy_conversion: bool,
}

fn base64_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(*chunk.get(1).unwrap_or(&0));
        let b2 = u32::from(*chunk.get(2).unwrap_or(&0));
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(ALPHABET[((triple >> 18) & 0x3f) as usize] as char);
        out.push(ALPHABET[((triple >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[((triple >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[(triple & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn open_error(format: &Format) -> Option<&'static str> {
    if format.available {
        None
    } else {
        Some("format-unavailable")
    }
}

/// Validate the selected path and read it into an explicit payload. Errors are
/// stable codes so the UI can localize recovery instructions.
pub fn read_selected_file(
    raw_path: &str,
    approved: &ApprovedLocalFiles,
) -> Result<LocalFilePayload, &'static str> {
    if raw_path.trim().is_empty() || raw_path.contains('\0') {
        return Err("inaccessible");
    }
    let path = Path::new(raw_path);
    if !path.is_absolute() {
        return Err("inaccessible");
    }
    if !approved.is_approved(path) {
        return Err("not-approved");
    }
    let canonical = fs::canonicalize(path).map_err(|_| "inaccessible")?;
    if super::fs_scope::check_not_protected(&canonical).is_err() {
        return Err("inaccessible");
    }
    let metadata = fs::metadata(&canonical).map_err(|_| "inaccessible")?;
    if !metadata.is_file() {
        return Err("inaccessible");
    }
    let format = format_for_path(&canonical).ok_or("unsupported-format")?;
    if let Some(code) = open_error(format) {
        return Err(code);
    }
    if metadata.len() > MAX_LOCAL_FILE_BYTES {
        return Err("too-large");
    }
    let bytes = fs::read(&canonical).map_err(|_| "inaccessible")?;
    if bytes.is_empty() && format.capability == "editable" {
        // An empty text file is valid, but an empty binary package is almost
        // always a truncated/corrupt file.
        if !matches!(format.ext, "txt" | "md" | "csv" | "tsv" | "svg") {
            return Err("corrupt");
        }
    }
    let name = canonical
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("file")
        .to_string();
    let directory = canonical
        .parent()
        .map(|parent| parent.to_string_lossy().into_owned())
        .unwrap_or_default();
    let imported = format.capability == "imported";
    let save_destination = if imported {
        format!("General Bots Drive · {}", format.target)
    } else {
        canonical.to_string_lossy().into_owned()
    };
    Ok(LocalFilePayload {
        name,
        path: canonical.to_string_lossy().into_owned(),
        directory,
        extension: format.ext.to_string(),
        mime: format.mime.to_string(),
        uti: format.uti.to_string(),
        family: format.family.to_string(),
        target_app: format.target.to_string(),
        capability: format.capability.to_string(),
        size: bytes.len() as u64,
        encoding: "base64".to_string(),
        content: base64_encode(&bytes),
        save_destination,
        requires_import_confirmation: imported || format.capability == "view-only",
        lossy_conversion: imported,
    })
}

#[tauri::command]
pub fn desktop_read_local_file(
    path: String,
    approved: State<'_, ApprovedLocalFiles>,
) -> Result<LocalFilePayload, String> {
    let payload = read_selected_file(&path, &approved).map_err(str::to_string)?;
    if let Ok(canonical) = fs::canonicalize(&path) {
        approved.forget(&canonical);
    }
    Ok(payload)
}

/// Native file picker for "Open from device"; the selected path is approved
/// only for this one read.
#[tauri::command]
pub fn desktop_pick_local_file(
    app: tauri::AppHandle,
    approved: State<'_, ApprovedLocalFiles>,
) -> Option<String> {
    use tauri_plugin_dialog::DialogExt;
    let picked = app
        .dialog()
        .file()
        .blocking_pick_file()
        .and_then(|file| file.into_path().ok())?;
    if format_for_path(&picked).map(|format| format.available).unwrap_or(false) {
        approved.approve(&picked);
        Some(picked.to_string_lossy().into_owned())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_round_trips_known_vectors() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"hello world"), "aGVsbG8gd29ybGQ=");
    }

    #[test]
    fn rejects_a_file_that_was_never_selected() {
        let approved = ApprovedLocalFiles::default();
        let result = read_selected_file("/tmp/never-selected.csv", &approved);
        assert_eq!(result, Err("not-approved"));
        assert_eq!(read_selected_file("", &approved), Err("inaccessible"));
        assert_eq!(read_selected_file("relative.csv", &approved), Err("inaccessible"));
    }

    #[test]
    fn approves_and_reads_a_supported_selected_file() {
        let dir = std::env::temp_dir().join(format!("gb-desktop-file-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("selected.txt");
        fs::write(&path, b"hello").expect("write fixture");
        let approved = ApprovedLocalFiles::default();
        approved.approve(&path);
        let payload = read_selected_file(path.to_string_lossy().as_ref(), &approved)
            .expect("read approved file");
        assert_eq!(payload.extension, "txt");
        assert_eq!(payload.target_app, "docs");
        assert_eq!(payload.capability, "editable");
        assert_eq!(payload.content, "aGVsbG8=");
        assert!(!payload.requires_import_confirmation);
        approved.forget(&path);
        assert_eq!(
            read_selected_file(path.to_string_lossy().as_ref(), &approved),
            Err("not-approved")
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unsupported_and_unavailable_formats_stay_closed() {
        let dir = std::env::temp_dir().join(format!("gb-desktop-fmt-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let exe = dir.join("setup.exe");
        let pdf = dir.join("archive.pdf");
        fs::write(&exe, b"MZ").expect("write fixture");
        fs::write(&pdf, b"%PDF-1.7").expect("write fixture");
        let approved = ApprovedLocalFiles::default();
        approved.approve(&exe);
        approved.approve(&pdf);
        assert_eq!(
            read_selected_file(exe.to_string_lossy().as_ref(), &approved),
            Err("unsupported-format")
        );
        assert_eq!(
            read_selected_file(pdf.to_string_lossy().as_ref(), &approved),
            Err("format-unavailable")
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
