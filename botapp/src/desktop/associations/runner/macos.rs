//! macOS file-association queries (Launch Services preferences, read-only)
//! and Open With guidance. Defaults are changed by the person in Finder.

use std::path::PathBuf;

use super::super::catalog::target_desktop_id;
use super::super::catalog::Format;
use super::{find_in_path, run_output};

pub(super) fn macos_bundle_id_for_desktop_id(desktop_id: &str) -> String {
    if let Some(app_id) = desktop_id
        .strip_prefix("org.generalbots.desktop.app.")
        .and_then(|rest| rest.strip_suffix(".desktop"))
    {
        return format!("org.generalbots.desktop.app.{app_id}");
    }
    if desktop_id == "org.generalbots.desktop.Launcher.desktop" {
        return "org.generalbots.desktop.Launcher".to_string();
    }
    desktop_id.to_string()
}

fn plist_path() -> Option<PathBuf> {
    let home = std::env::var("HOME").ok()?;
    if home.trim().is_empty() {
        return None;
    }
    Some(PathBuf::from(home).join(
        "Library/Preferences/com.apple.LaunchServices/com.apple.launchservices.secure.plist",
    ))
}

pub(super) fn parse_macos_default(value: &serde_json::Value, format: &Format) -> Option<String> {
    let handlers = if let Some(array) = value.as_array() {
        array
    } else {
        value.get("LSHandlers")?.as_array()?
    };
    for entry in handlers {
        let content_type = entry
            .get("LSHandlerContentType")
            .or_else(|| entry.get("LSContentType"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let content_tag = entry
            .get("LSHandlerContentTag")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let matches = content_type.eq_ignore_ascii_case(format.uti)
            || content_type.eq_ignore_ascii_case(format.mime)
            || content_tag.eq_ignore_ascii_case(format.ext);
        if !matches {
            continue;
        }
        for key in ["LSHandlerRoleAll", "LSHandlerRoleEditor", "LSHandlerRoleViewer"] {
            if let Some(handler) = entry.get(key).and_then(|v| v.as_str()) {
                if handler.is_empty() {
                    continue;
                }
                if let Some(app_id) = handler.strip_prefix("org.generalbots.desktop.app.") {
                    return Some(target_desktop_id(app_id));
                }
                return Some(handler.to_string());
            }
        }
    }
    None
}

pub(super) fn query_default(format: &Format) -> Result<Option<String>, String> {
    let Some(path) = plist_path() else {
        return Ok(None);
    };
    if !path.is_file() {
        return Ok(None);
    }
    let Some(path_text) = path.to_str() else {
        return Ok(None);
    };
    let output = run_output(
        "plutil",
        &["-convert", "json", "-o", "-", path_text],
        "plutil",
    )?;
    if !output.status.success() {
        return Ok(None);
    }
    let parsed: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("parse LaunchServices preferences: {e}"))?;
    Ok(parse_macos_default(&parsed, format))
}

pub(super) fn handler_exists(desktop_id: &str) -> bool {
    let bundle = macos_bundle_id_for_desktop_id(desktop_id);
    if bundle.starts_with("com.apple.") {
        return true;
    }
    if bundle.starts_with("org.generalbots.desktop.") {
        for base in ["/Applications/General Bots", "~/Applications/General Bots"] {
            let expanded = if let Some(rest) = base.strip_prefix("~/") {
                match std::env::var("HOME") {
                    Ok(home) if !home.trim().is_empty() => PathBuf::from(home).join(rest),
                    _ => continue,
                }
            } else {
                PathBuf::from(base)
            };
            if expanded.is_dir() {
                return true;
            }
        }
        return false;
    }
    if !find_in_path("mdfind") {
        return false;
    }
    let query = format!("kMDItemCFBundleIdentifier == \"{bundle}\"");
    run_output("mdfind", &[&query], "mdfind")
        .map(|output| {
            output.status.success()
                && !String::from_utf8_lossy(&output.stdout).trim().is_empty()
        })
        .unwrap_or(false)
}
