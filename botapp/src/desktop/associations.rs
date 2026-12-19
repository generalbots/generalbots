//! Desktop Edition file associations (#4179).
//!
//! One catalog shared with the web UI (`01c_desktop_catalog.js`, validated by
//! the botcheck desktop test). Applying a selection records the previous
//! default before changing it, re-reads actual OS state rather than trusting
//! the request, restores a still-valid prior handler only when General Bots is
//! still the default, and never writes protected Windows UserChoice values.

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
    let normalized = ext.trim_start_matches('.').to_ascii_lowercase();
    FORMATS.iter().find(|row| row.ext == normalized)
}

pub fn format_for_path(path: &Path) -> Option<&'static Format> {
    let ext = path.extension()?.to_str()?;
    format_for_ext(ext)
}

pub fn target_desktop_id(app: &str) -> String {
    format!("org.generalbots.desktop.app.{app}.desktop")
}

pub fn launcher_desktop_id() -> &'static str {
    "org.generalbots.desktop.Launcher.desktop"
}

fn config_root() -> PathBuf {
    if let Ok(path) = std::env::var("XDG_CONFIG_HOME") {
        let trimmed = path.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if !home.trim().is_empty() {
            return PathBuf::from(home).join(".config");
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

pub trait Runner {
    fn available(&self) -> bool;
    fn unavailable_reason(&self) -> String;
    fn query_default(&self, mime: &str) -> Result<Option<String>, String>;
    fn set_default(&self, mime: &str, desktop_id: &str) -> Result<(), String>;
    fn clear_default(&self, mime: &str, our_desktop_id: &str) -> Result<(), String>;
    fn handler_exists(&self, desktop_id: &str) -> bool;
    fn open_settings(&self) -> Result<(), String>;
}

pub struct SystemRunner;

fn find_in_path(name: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| {
            std::env::split_paths(&paths).any(|dir| dir.join(name).is_file())
        })
        .unwrap_or(false)
}

impl Runner for SystemRunner {
    fn available(&self) -> bool {
        cfg!(target_os = "linux") && find_in_path("xdg-mime")
    }

    fn unavailable_reason(&self) -> String {
        if cfg!(target_os = "linux") {
            "The xdg-mime utility is not installed. Install xdg-utils or use your system's default apps settings.".to_string()
        } else {
            "This platform's default-app chooser is managed in system settings.".to_string()
        }
    }

    fn query_default(&self, mime: &str) -> Result<Option<String>, String> {
        if !cfg!(target_os = "linux") {
            return Err(self.unavailable_reason());
        }
        let output = crate::desktop::safe_command::SafeCommand::new("xdg-mime")
            .map_err(|e| e.to_string())?
            .arg("query")
            .map_err(|e| e.to_string())?
            .arg("default")
            .map_err(|e| e.to_string())?
            .arg(mime)
            .map_err(|e| e.to_string())?
            .output()
            .map_err(|e| format!("xdg-mime query failed: {e}"))?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
        }
        let value = String::from_utf8_lossy(&output.stdout).trim().to_string();
        Ok(if value.is_empty() { None } else { Some(value) })
    }

    fn set_default(&self, mime: &str, desktop_id: &str) -> Result<(), String> {
        if !cfg!(target_os = "linux") {
            return Err(self.unavailable_reason());
        }
        let output = crate::desktop::safe_command::SafeCommand::new("xdg-mime")
            .map_err(|e| e.to_string())?
            .arg("default")
            .map_err(|e| e.to_string())?
            .arg(desktop_id)
            .map_err(|e| e.to_string())?
            .arg(mime)
            .map_err(|e| e.to_string())?
            .output()
            .map_err(|e| format!("xdg-mime default failed: {e}"))?;
        if output.status.success() {
            Ok(())
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            Err(if stderr.is_empty() {
                "xdg-mime default could not update the handler".to_string()
            } else {
                stderr
            })
        }
    }

    fn clear_default(&self, mime: &str, our_desktop_id: &str) -> Result<(), String> {
        let path = config_root().join("mimeapps.list");
        let raw = match fs::read_to_string(&path) {
            Ok(value) => value,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(format!("read mimeapps.list: {error}")),
        };
        let mut lines: Vec<String> = Vec::new();
        let mut in_defaults = false;
        let mut changed = false;
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                in_defaults = trimmed == "[Default Applications]";
                lines.push(line.to_string());
                continue;
            }
            if !in_defaults {
                lines.push(line.to_string());
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                lines.push(line.to_string());
                continue;
            };
            if key.trim() != mime {
                lines.push(line.to_string());
                continue;
            }
            let kept: Vec<&str> = value
                .split(';')
                .map(str::trim)
                .filter(|entry| !entry.is_empty() && *entry != our_desktop_id)
                .collect();
            changed = true;
            if kept.is_empty() {
                continue;
            }
            lines.push(format!("{key}={};", kept.join(";")));
        }
        if !changed {
            return Ok(());
        }
        let mut body = lines.join("\n");
        if raw.ends_with('\n') || !body.is_empty() {
            body.push('\n');
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("create config folder: {e}"))?;
        }
        let tmp = path.with_extension("list.tmp");
        fs::write(&tmp, body).map_err(|e| format!("write mimeapps.list: {e}"))?;
        fs::rename(&tmp, &path).map_err(|e| format!("replace mimeapps.list: {e}"))?;
        Ok(())
    }

    fn handler_exists(&self, desktop_id: &str) -> bool {
        if desktop_id.trim().is_empty() {
            return false;
        }
        let mut dirs: Vec<PathBuf> = Vec::new();
        match std::env::var("XDG_DATA_HOME") {
            Ok(data_home) if !data_home.trim().is_empty() => {
                dirs.push(PathBuf::from(data_home).join("applications"));
            }
            _ => {
                if let Ok(home) = std::env::var("HOME") {
                    dirs.push(PathBuf::from(home).join(".local/share/applications"));
                }
            }
        }
        if let Ok(data_dirs) = std::env::var("XDG_DATA_DIRS") {
            for dir in data_dirs.split(':') {
                if !dir.trim().is_empty() {
                    dirs.push(PathBuf::from(dir).join("applications"));
                }
            }
        } else {
            dirs.push(PathBuf::from("/usr/local/share/applications"));
            dirs.push(PathBuf::from("/usr/share/applications"));
        }
        dirs.into_iter().any(|dir| dir.join(desktop_id).is_file())
    }

    fn open_settings(&self) -> Result<(), String> {
        if !cfg!(target_os = "linux") {
            return Err(self.unavailable_reason());
        }
        let candidates: [(&str, &[&str]); 2] = [
            ("gnome-control-center", &["default-apps"]),
            ("systemsettings5", &["kcm_componentchooser"]),
        ];
        for (program, args) in candidates {
            if !find_in_path(program) {
                continue;
            }
            let mut command = crate::desktop::safe_command::SafeCommand::new(program)
                .map_err(|e| format!("open system settings: {e}"))?;
            for arg in args {
                command = command
                    .arg(arg)
                    .map_err(|e| format!("open system settings: {e}"))?;
            }
            command
                .spawn()
                .map_err(|e| format!("open system settings: {e}"))?;
            return Ok(());
        }
        Err(self.unavailable_reason())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FormatStatus {
    pub extension: String,
    pub mime: String,
    pub target: String,
    pub capability: String,
    pub available: bool,
    pub ours: bool,
    pub state: String,
    pub current_handler: Option<String>,
    pub reason: Option<String>,
}

pub fn status_with<R: Runner>(runner: &R, formats: &[Format]) -> Vec<FormatStatus> {
    let mut out = Vec::new();
    for row in formats {
        let desktop_id = target_desktop_id(row.target);
        let mut status = FormatStatus {
            extension: row.ext.to_string(),
            mime: row.mime.to_string(),
            target: row.target.to_string(),
            capability: row.capability.to_string(),
            available: row.available,
            ours: false,
            state: "unknown".to_string(),
            current_handler: None,
            reason: row.reason.map(str::to_string),
        };
        if !row.available {
            status.state = "unavailable".to_string();
            out.push(status);
            continue;
        }
        if !runner.available() {
            status.reason = Some(runner.unavailable_reason());
            out.push(status);
            continue;
        }
        match runner.query_default(row.mime) {
            Ok(Some(current)) => {
                status.ours = current == desktop_id;
                status.state = if status.ours { "default" } else { "other" }.to_string();
                status.current_handler = Some(current);
            }
            Ok(None) => {
                status.state = "none".to_string();
            }
            Err(error) => {
                status.state = "unknown".to_string();
                status.reason = Some(error);
            }
        }
        out.push(status);
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApplyResult {
    pub extension: String,
    pub status: String,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApplyOutcome {
    pub results: Vec<ApplyResult>,
    pub summary: String,
}

fn normalize_ext(raw: &str) -> String {
    raw.trim().trim_start_matches('.').to_ascii_lowercase()
}

/// Apply explicit additions and removals. Partial success is reported per
/// extension; the manifest is updated only after the OS call succeeded so a
/// failed step can be retried.
pub fn apply_with<R: Runner>(
    runner: &R,
    manifest: &mut Manifest,
    add: &[String],
    remove: &[String],
) -> ApplyOutcome {
    let mut results = Vec::new();
    if !runner.available() {
        for ext in add.iter().chain(remove.iter()) {
            results.push(ApplyResult {
                extension: normalize_ext(ext),
                status: "restricted".to_string(),
                reason: Some(runner.unavailable_reason()),
            });
        }
        return summarize(results);
    }

    let mut seen_add = std::collections::BTreeSet::new();
    for raw in add {
        let ext = normalize_ext(raw);
        if !seen_add.insert(ext.clone()) {
            continue;
        }
        let Some(row) = format_for_ext(&ext) else {
            results.push(ApplyResult {
                extension: ext,
                status: "failed".to_string(),
                reason: Some("Unknown file extension".to_string()),
            });
            continue;
        };
        if !row.available {
            results.push(ApplyResult {
                extension: ext,
                status: "restricted".to_string(),
                reason: row.reason.map(str::to_string),
            });
            continue;
        }
        let desktop_id = target_desktop_id(row.target);
        match runner.query_default(row.mime) {
            Ok(current) => {
                if current.as_deref() == Some(desktop_id.as_str()) {
                    results.push(ApplyResult {
                        extension: ext,
                        status: "applied".to_string(),
                        reason: None,
                    });
                    continue;
                }
                let previous = current.filter(|value| value != &desktop_id);
                match runner.set_default(row.mime, &desktop_id) {
                    Ok(()) => {
                        manifest.defaults.insert(
                            ext.clone(),
                            SavedDefault {
                                previous: previous.clone(),
                            },
                        );
                        results.push(ApplyResult {
                            extension: ext,
                            status: "applied".to_string(),
                            reason: None,
                        });
                    }
                    Err(error) => {
                        results.push(ApplyResult {
                            extension: ext,
                            status: "failed".to_string(),
                            reason: Some(error),
                        });
                    }
                }
            }
            Err(error) => {
                results.push(ApplyResult {
                    extension: ext,
                    status: "failed".to_string(),
                    reason: Some(error),
                });
            }
        }
    }

    let mut seen_remove = std::collections::BTreeSet::new();
    for raw in remove {
        let ext = normalize_ext(raw);
        if !seen_remove.insert(ext.clone()) {
            continue;
        }
        let Some(row) = format_for_ext(&ext) else {
            results.push(ApplyResult {
                extension: ext,
                status: "failed".to_string(),
                reason: Some("Unknown file extension".to_string()),
            });
            continue;
        };
        let desktop_id = target_desktop_id(row.target);
        match runner.query_default(row.mime) {
            Ok(Some(current)) if current == desktop_id => {
                let previous = manifest
                    .defaults
                    .get(&ext)
                    .and_then(|saved| saved.previous.clone())
                    .filter(|candidate| {
                        candidate != &desktop_id
                            && runner.handler_exists(candidate)
                    });
                let outcome = if let Some(prior) = previous {
                    runner
                        .set_default(row.mime, &prior)
                        .map(|()| "restored".to_string())
                } else {
                    runner
                        .clear_default(row.mime, &desktop_id)
                        .map(|()| "removed".to_string())
                };
                match outcome {
                    Ok(status) => {
                        manifest.defaults.remove(&ext);
                        results.push(ApplyResult {
                            extension: ext,
                            status,
                            reason: None,
                        });
                    }
                    Err(error) => {
                        results.push(ApplyResult {
                            extension: ext,
                            status: "failed".to_string(),
                            reason: Some(error),
                        });
                    }
                }
            }
            Ok(_) => {
                // The user picked another default after us: leave it alone.
                manifest.defaults.remove(&ext);
                results.push(ApplyResult {
                    extension: ext,
                    status: "skipped".to_string(),
                    reason: Some("A newer user choice is still active".to_string()),
                });
            }
            Err(error) => {
                results.push(ApplyResult {
                    extension: ext,
                    status: "failed".to_string(),
                    reason: Some(error),
                });
            }
        }
    }
    summarize(results)
}

fn summarize(results: Vec<ApplyResult>) -> ApplyOutcome {
    let mut ok = 0usize;
    let mut failed = 0usize;
    let mut pending = 0usize;
    let mut skipped = 0usize;
    for row in &results {
        match row.status.as_str() {
            "applied" | "removed" | "restored" => ok += 1,
            "pending" => pending += 1,
            "skipped" => skipped += 1,
            _ => failed += 1,
        }
    }
    let summary = if results.is_empty() {
        "No association changes were requested.".to_string()
    } else if failed == 0 && pending == 0 && skipped == 0 {
        format!("{ok} file association(s) updated.")
    } else {
        format!(
            "{ok} applied, {pending} pending, {failed} failed, {skipped} left unchanged."
        )
    };
    ApplyOutcome { results, summary }
}

/// Uninstall cleanup: only clear or restore entries General Bots still owns.
pub fn restore_owned_defaults<R: Runner>(runner: &R, manifest: &mut Manifest) -> ApplyOutcome {
    let mut results = Vec::new();
    if !runner.available() {
        return summarize(results);
    }
    let keys: Vec<String> = manifest.defaults.keys().cloned().collect();
    for ext in keys {
        let Some(row) = format_for_ext(&ext) else {
            manifest.defaults.remove(&ext);
            continue;
        };
        let desktop_id = target_desktop_id(row.target);
        match runner.query_default(row.mime) {
            Ok(Some(current)) if current == desktop_id => {
                let previous = manifest
                    .defaults
                    .get(&ext)
                    .and_then(|saved| saved.previous.clone())
                    .filter(|candidate| {
                        candidate != &desktop_id
                            && runner.handler_exists(candidate)
                    });
                let outcome = if let Some(prior) = previous {
                    runner
                        .set_default(row.mime, &prior)
                        .map(|()| "restored".to_string())
                } else {
                    runner
                        .clear_default(row.mime, &desktop_id)
                        .map(|()| "removed".to_string())
                };
                match outcome {
                    Ok(status) => {
                        manifest.defaults.remove(&ext);
                        results.push(ApplyResult {
                            extension: ext,
                            status,
                            reason: None,
                        });
                    }
                    Err(error) => {
                        results.push(ApplyResult {
                            extension: ext,
                            status: "failed".to_string(),
                            reason: Some(error),
                        });
                    }
                }
            }
            Ok(_) => {
                manifest.defaults.remove(&ext);
            }
            Err(error) => {
                results.push(ApplyResult {
                    extension: ext,
                    status: "failed".to_string(),
                    reason: Some(error),
                });
            }
        }
    }
    summarize(results)
}

fn status_payload() -> serde_json::Value {
    let runner = SystemRunner;
    let available = runner.available();
    let formats = status_with(&runner, FORMATS);
    let manifest = load_manifest(&manifest_path());
    serde_json::json!({
        "available": available,
        "reason": if available { serde_json::Value::Null } else { serde_json::Value::String(runner.unavailable_reason()) },
        "platform": std::env::consts::OS,
        "ownedDefaults": manifest.defaults.len(),
        "formats": formats,
    })
}

#[tauri::command]
pub fn desktop_file_association_status() -> serde_json::Value {
    status_payload()
}

#[tauri::command]
pub fn desktop_set_file_associations(
    add: Option<Vec<String>>,
    remove: Option<Vec<String>>,
) -> Result<serde_json::Value, String> {
    let runner = SystemRunner;
    let path = manifest_path();
    let mut manifest = load_manifest(&path);
    let add = add.unwrap_or_default();
    let remove = remove.unwrap_or_default();
    // Reject anything not in the shared catalog or explicitly unavailable.
    for ext in add.iter().chain(remove.iter()) {
        let normalized = normalize_ext(ext);
        let Some(row) = format_for_ext(&normalized) else {
            return Err(format!("Unsupported file extension: {normalized}"));
        };
        if add.iter().any(|value| normalize_ext(value) == normalized) && !row.available {
            return Err(row.reason.unwrap_or("This format is unavailable").to_string());
        }
    }
    let outcome = apply_with(&runner, &mut manifest, &add, &remove);
    save_manifest(&path, &manifest)?;
    serde_json::to_value(outcome).map_err(|e| format!("serialize association result: {e}"))
}

#[tauri::command]
pub fn desktop_open_file_association_settings() -> Result<(), String> {
    SystemRunner.open_settings()
}

/// Called by the hidden uninstall switch after the app binary still exists.
pub fn cleanup_owned_associations() -> ApplyOutcome {
    let runner = SystemRunner;
    let path = manifest_path();
    let mut manifest = load_manifest(&path);
    let outcome = restore_owned_defaults(&runner, &mut manifest);
    if manifest.defaults.is_empty() {
        let _ = fs::remove_file(&path);
    } else {
        let _ = save_manifest(&path, &manifest);
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct FakeRunner {
        available: bool,
        defaults: RefCell<BTreeMap<String, String>>,
        handlers: Vec<String>,
        fail_set: Vec<String>,
    }

    impl FakeRunner {
        fn new() -> Self {
            Self {
                available: true,
                defaults: RefCell::new(BTreeMap::new()),
                handlers: vec![
                    target_desktop_id("docs"),
                    target_desktop_id("sheet"),
                    target_desktop_id("slides"),
                    target_desktop_id("photos"),
                    "other-viewer.desktop".to_string(),
                ],
                fail_set: Vec::new(),
            }
        }
    }

    impl Runner for FakeRunner {
        fn available(&self) -> bool { self.available }
        fn unavailable_reason(&self) -> String { "offline fake".to_string() }
        fn query_default(&self, mime: &str) -> Result<Option<String>, String> {
            Ok(self.defaults.borrow().get(mime).cloned())
        }
        fn set_default(&self, mime: &str, desktop_id: &str) -> Result<(), String> {
            if self.fail_set.iter().any(|prefix| mime.starts_with(prefix)) {
                return Err("policy restriction".to_string());
            }
            self.defaults
                .borrow_mut()
                .insert(mime.to_string(), desktop_id.to_string());
            Ok(())
        }
        fn clear_default(&self, mime: &str, _our_desktop_id: &str) -> Result<(), String> {
            self.defaults.borrow_mut().remove(mime);
            Ok(())
        }
        fn handler_exists(&self, desktop_id: &str) -> bool {
            self.handlers.iter().any(|item| item == desktop_id)
        }
        fn open_settings(&self) -> Result<(), String> { Ok(()) }
    }

    #[test]
    fn catalog_matches_required_families_and_has_unique_extensions() {
        let mut seen = std::collections::BTreeSet::new();
        for row in FORMATS {
            assert!(seen.insert(row.ext), "duplicate extension {}", row.ext);
            assert!(!row.mime.is_empty());
            assert!(!row.uti.is_empty());
            assert!(row.available || row.reason.is_some());
            assert!(["editable", "view-only", "imported"].contains(&row.capability));
        }
        for ext in ["docx", "doc", "odt", "rtf", "txt", "xlsx", "xls", "ods", "csv", "tsv",
                    "pptx", "ppt", "odp", "jpg", "jpeg", "png", "gif", "webp", "bmp", "tiff",
                    "svg", "heic", "avif"] {
            assert!(format_for_ext(ext).is_some(), "missing {ext}");
        }
    }

    #[test]
    fn status_reports_current_owner_and_unknown_without_fake_defaults() {
        let runner = FakeRunner::new();
        runner
            .defaults
            .borrow_mut()
            .insert("application/vnd.openxmlformats-officedocument.wordprocessingml.document".to_string(), target_desktop_id("docs"));
        let rows = status_with(&runner, FORMATS);
        let docx = rows.iter().find(|row| row.extension == "docx").unwrap();
        assert!(docx.ours);
        assert_eq!(docx.state, "default");
        let png = rows.iter().find(|row| row.extension == "png").unwrap();
        assert!(!png.ours);
        assert_eq!(png.state, "none");
        let pdf = rows.iter().find(|row| row.extension == "pdf").unwrap();
        assert_eq!(pdf.state, "unavailable");
        assert!(pdf.reason.is_some());
    }

    #[test]
    fn apply_add_records_previous_and_remove_restores_only_when_ours() {
        let runner = FakeRunner::new();
        runner.defaults.borrow_mut().insert(
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document".to_string(),
            "other-viewer.desktop".to_string(),
        );
        let mut manifest = Manifest::default();
        let outcome = apply_with(&runner, &mut manifest, &["docx".to_string()], &[]);
        assert_eq!(outcome.results[0].status, "applied");
        assert_eq!(manifest.defaults["docx"].previous.as_deref(), Some("other-viewer.desktop"));

        // Restoring a still-valid prior handler.
        let outcome = apply_with(&runner, &mut manifest, &[], &["docx".to_string()]);
        assert_eq!(outcome.results[0].status, "restored");
        assert_eq!(
            runner.query_default("application/vnd.openxmlformats-officedocument.wordprocessingml.document").unwrap().as_deref(),
            Some("other-viewer.desktop")
        );
        assert!(!manifest.defaults.contains_key("docx"));
    }

    #[test]
    fn remove_leaves_a_later_user_choice_untouched() {
        let runner = FakeRunner::new();
        let mut manifest = Manifest::default();
        apply_with(&runner, &mut manifest, &["png".to_string()], &[]);
        runner
            .defaults
            .borrow_mut()
            .insert("image/png".to_string(), "other-viewer.desktop".to_string());
        let outcome = apply_with(&runner, &mut manifest, &[], &["png".to_string()]);
        assert_eq!(outcome.results[0].status, "skipped");
        assert_eq!(
            runner.query_default("image/png").unwrap().as_deref(),
            Some("other-viewer.desktop")
        );
        assert!(!manifest.defaults.contains_key("png"));
    }

    #[test]
    fn remove_clears_when_prior_handler_is_no_longer_installed() {
        let runner = FakeRunner::new();
        runner.defaults.borrow_mut().insert("image/png".to_string(), "gone.desktop".to_string());
        let mut manifest = Manifest::default();
        apply_with(&runner, &mut manifest, &["png".to_string()], &[]);
        let outcome = apply_with(&runner, &mut manifest, &[], &["png".to_string()]);
        assert_eq!(outcome.results[0].status, "removed");
        assert_eq!(runner.query_default("image/png").unwrap(), None);
    }

    #[test]
    fn partial_failure_is_reported_per_extension_and_does_not_claim_success() {
        let mut runner = FakeRunner::new();
        runner.fail_set.push("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_owned());
        let mut manifest = Manifest::default();
        let outcome = apply_with(
            &runner,
            &mut manifest,
            &["docx".to_string(), "xlsx".to_string()],
            &[],
        );
        let docx = outcome.results.iter().find(|row| row.extension == "docx").unwrap();
        let xlsx = outcome.results.iter().find(|row| row.extension == "xlsx").unwrap();
        assert_eq!(docx.status, "applied");
        assert_eq!(xlsx.status, "failed");
        assert!(outcome.summary.contains("failed"));
        assert!(manifest.defaults.contains_key("docx"));
        assert!(!manifest.defaults.contains_key("xlsx"));
    }

    #[test]
    fn unavailable_formats_are_rejected_before_touching_os_state() {
        let runner = FakeRunner::new();
        let mut manifest = Manifest::default();
        let outcome = apply_with(&runner, &mut manifest, &["pdf".to_string()], &[]);
        assert_eq!(outcome.results[0].status, "restricted");
        assert!(runner.defaults.borrow().is_empty(), "OS defaults must stay untouched");
        assert!(manifest.defaults.is_empty());
    }

    #[test]
    fn uninstall_cleanup_removes_owned_without_touching_new_user_choice() {
        let runner = FakeRunner::new();
        let mut manifest = Manifest::default();
        apply_with(&runner, &mut manifest, &["docx".to_string(), "png".to_string()], &[]);
        runner
            .defaults
            .borrow_mut()
            .insert("image/png".to_string(), "other-viewer.desktop".to_string());
        let outcome = restore_owned_defaults(&runner, &mut manifest);
        assert!(outcome.results.iter().any(|row| row.extension == "docx" && row.status == "removed"));
        assert_eq!(
            runner.query_default("image/png").unwrap().as_deref(),
            Some("other-viewer.desktop")
        );
        assert!(manifest.defaults.is_empty());
    }
}
