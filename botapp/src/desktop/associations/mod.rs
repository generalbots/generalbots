//! Desktop Edition file associations (#4179).
//!
//! One catalog shared with the web UI (`01c_desktop_catalog.js`, validated by
//! the botcheck desktop test). Applying a selection records the previous
//! default before changing it, re-reads actual OS state rather than trusting
//! the request, restores a still-valid prior handler only when General Bots is
//! still the default, and never writes protected Windows UserChoice values.

mod apply;
mod catalog;
mod runner;
#[cfg(test)]
mod tests;

pub use apply::{
    apply_with, restore_owned_defaults, status_with, ApplyOutcome, ApplyResult, FormatStatus,
};
pub use catalog::{
    format_for_ext, format_for_mime, format_for_path, launcher_desktop_id, load_manifest,
    manifest_path, save_manifest, target_desktop_id, Format, Manifest, SavedDefault, FORMATS,
    MANIFEST_VERSION,
};
pub use runner::{Runner, SystemRunner};

use std::fs;

use catalog::normalize_ext;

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
    if manifest.defaults.is_empty() || cfg!(any(target_os = "windows", target_os = "macos")) {
        let _ = fs::remove_file(&path);
    } else {
        let _ = save_manifest(&path, &manifest);
    }
    outcome
}
