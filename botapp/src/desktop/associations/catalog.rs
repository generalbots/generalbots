//! Shared desktop file-format catalog and association manifest.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const MANIFEST_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy)]
pub struct Format {
    pub ext: &'static str,
    pub mime: &'static str,
    pub uti: &'static str,
    pub family: &'static str,
    pub target: &'static str,
    pub capability: &'static str,
    pub available: bool,
    pub reason: Option<&'static str>,
}

/// Mirrors `FORMATS` in botui/ui/suite/js/window-manager/01c_desktop_catalog.js.
pub const FORMATS: &[Format] = &[
    Format { ext: "docx", mime: "application/vnd.openxmlformats-officedocument.wordprocessingml.document", uti: "org.openxmlformats.wordprocessingml.document", family: "documents", target: "docs", capability: "editable", available: true, reason: None },
    Format { ext: "doc", mime: "application/msword", uti: "com.microsoft.word.doc", family: "documents", target: "docs", capability: "imported", available: true, reason: None },
    Format { ext: "odt", mime: "application/vnd.oasis.opendocument.text", uti: "org.oasis-open.opendocument.text", family: "documents", target: "docs", capability: "imported", available: true, reason: None },
    Format { ext: "rtf", mime: "application/rtf", uti: "public.rtf", family: "documents", target: "docs", capability: "imported", available: true, reason: None },
    Format { ext: "txt", mime: "text/plain", uti: "public.plain-text", family: "documents", target: "docs", capability: "editable", available: true, reason: None },
    Format { ext: "md", mime: "text/markdown", uti: "net.daringfireball.markdown", family: "documents", target: "docs", capability: "editable", available: true, reason: None },
    Format { ext: "pdf", mime: "application/pdf", uti: "com.adobe.pdf", family: "documents", target: "docs", capability: "view-only", available: false, reason: Some("PDF opening is not available in Docs yet.") },
    Format { ext: "xlsx", mime: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", uti: "org.openxmlformats.spreadsheetml.sheet", family: "spreadsheets", target: "sheet", capability: "editable", available: true, reason: None },
    Format { ext: "xls", mime: "application/vnd.ms-excel", uti: "com.microsoft.excel.xls", family: "spreadsheets", target: "sheet", capability: "imported", available: true, reason: None },
    Format { ext: "ods", mime: "application/vnd.oasis.opendocument.spreadsheet", uti: "org.oasis-open.opendocument.spreadsheet", family: "spreadsheets", target: "sheet", capability: "imported", available: true, reason: None },
    Format { ext: "csv", mime: "text/csv", uti: "public.comma-separated-values-text", family: "spreadsheets", target: "sheet", capability: "editable", available: true, reason: None },
    Format { ext: "tsv", mime: "text/tab-separated-values", uti: "public.tab-separated-values-text", family: "spreadsheets", target: "sheet", capability: "editable", available: true, reason: None },
    Format { ext: "xlsb", mime: "application/vnd.ms-excel.sheet.binary.macroEnabled.12", uti: "com.microsoft.excel.sheet.binary.macroenabled.12", family: "spreadsheets", target: "sheet", capability: "imported", available: false, reason: Some("Binary Excel workbooks (.xlsb) are not supported yet.") },
    Format { ext: "pptx", mime: "application/vnd.openxmlformats-officedocument.presentationml.presentation", uti: "org.openxmlformats.presentationml.presentation", family: "presentations", target: "slides", capability: "editable", available: true, reason: None },
    Format { ext: "ppt", mime: "application/vnd.ms-powerpoint", uti: "com.microsoft.powerpoint.ppt", family: "presentations", target: "slides", capability: "imported", available: true, reason: None },
    Format { ext: "odp", mime: "application/vnd.oasis.opendocument.presentation", uti: "org.oasis-open.opendocument.presentation", family: "presentations", target: "slides", capability: "imported", available: true, reason: None },
    Format { ext: "ppsx", mime: "application/vnd.openxmlformats-officedocument.presentationml.slideshow", uti: "org.openxmlformats.presentationml.slideshow", family: "presentations", target: "slides", capability: "view-only", available: false, reason: Some("Slideshow files (.ppsx) are not supported yet.") },
    Format { ext: "jpg", mime: "image/jpeg", uti: "public.jpeg", family: "images", target: "photos", capability: "editable", available: true, reason: None },
    Format { ext: "jpeg", mime: "image/jpeg", uti: "public.jpeg", family: "images", target: "photos", capability: "editable", available: true, reason: None },
    Format { ext: "png", mime: "image/png", uti: "public.png", family: "images", target: "photos", capability: "editable", available: true, reason: None },
    Format { ext: "gif", mime: "image/gif", uti: "com.compuserve.gif", family: "images", target: "photos", capability: "view-only", available: true, reason: None },
    Format { ext: "webp", mime: "image/webp", uti: "org.webmproject.webp", family: "images", target: "photos", capability: "editable", available: true, reason: None },
    Format { ext: "bmp", mime: "image/bmp", uti: "com.microsoft.bmp", family: "images", target: "photos", capability: "imported", available: true, reason: None },
    Format { ext: "tiff", mime: "image/tiff", uti: "public.tiff", family: "images", target: "photos", capability: "imported", available: true, reason: None },
    Format { ext: "tif", mime: "image/tiff", uti: "public.tiff", family: "images", target: "photos", capability: "imported", available: true, reason: None },
    Format { ext: "svg", mime: "image/svg+xml", uti: "public.svg-image", family: "images", target: "photos", capability: "view-only", available: true, reason: None },
    Format { ext: "heic", mime: "image/heic", uti: "public.heic", family: "images", target: "photos", capability: "imported", available: true, reason: None },
    Format { ext: "avif", mime: "image/avif", uti: "public.avif", family: "images", target: "photos", capability: "editable", available: true, reason: None },
    Format { ext: "raw", mime: "image/x-dcraw", uti: "public.camera-raw-image", family: "images", target: "photos", capability: "imported", available: false, reason: Some("Camera RAW photos are not supported yet.") },
];

pub fn format_for_ext(ext: &str) -> Option<&'static Format> {
    let normalized = normalize_ext(ext);
    FORMATS.iter().find(|row| row.ext == normalized)
}

pub fn format_for_mime(mime: &str) -> Option<&'static Format> {
    let wanted = mime.trim().to_ascii_lowercase();
    FORMATS.iter().find(|row| row.mime.eq_ignore_ascii_case(&wanted))
}

pub fn format_for_path(path: &Path) -> Option<&'static Format> {
    let ext = path.extension()?.to_str()?;
    format_for_ext(ext)
}

pub fn normalize_ext(raw: &str) -> String {
    raw.trim().trim_start_matches('.').to_ascii_lowercase()
}

pub fn target_desktop_id(app: &str) -> String {
    format!("org.generalbots.desktop.app.{app}.desktop")
}

pub fn launcher_desktop_id() -> &'static str {
    "org.generalbots.desktop.Launcher.desktop"
}

pub fn config_root() -> PathBuf {
    if let Ok(path) = std::env::var("XDG_CONFIG_HOME") {
        let trimmed = path.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    if cfg!(target_os = "windows") {
        if let Ok(appdata) = std::env::var("APPDATA") {
            if !appdata.trim().is_empty() {
                return PathBuf::from(appdata).join("GeneralBots");
            }
        }
    }
    if cfg!(target_os = "macos") {
        if let Ok(home) = std::env::var("HOME") {
            if !home.trim().is_empty() {
                return PathBuf::from(home)
                    .join("Library")
                    .join("Application Support")
                    .join("GeneralBots");
            }
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if !home.trim().is_empty() {
            return PathBuf::from(home).join(".config");
        }
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        if !profile.trim().is_empty() {
            return PathBuf::from(profile).join(".config");
        }
    }
    PathBuf::from(".config")
}

pub fn manifest_path() -> PathBuf {
    config_root().join("general-bots").join("file-associations.json")
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SavedDefault {
    /// Previous OS default before General Bots was selected, if it was known.
    pub previous: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub version: u32,
    pub defaults: BTreeMap<String, SavedDefault>,
}

impl Default for Manifest {
    fn default() -> Self {
        Self {
            version: MANIFEST_VERSION,
            defaults: BTreeMap::new(),
        }
    }
}

pub fn load_manifest(path: &Path) -> Manifest {
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Manifest>(&raw).ok())
        .filter(|manifest| manifest.version == MANIFEST_VERSION)
        .unwrap_or_default()
}

pub fn save_manifest(path: &Path, manifest: &Manifest) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create config folder: {e}"))?;
    }
    let raw = serde_json::to_string_pretty(manifest)
        .map_err(|e| format!("serialize association manifest: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, raw).map_err(|e| format!("write association manifest: {e}"))?;
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp, path).map_err(|e| format!("replace association manifest: {e}"))?;
    Ok(())
}
