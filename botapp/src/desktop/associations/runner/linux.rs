//! Linux file-association checks through `xdg-mime` and `mimeapps.list`.

use std::fs;
use std::path::PathBuf;

use super::super::catalog::config_root;
use super::{find_in_path, run_output, spawn_program};

pub(super) fn query_default(mime: &str) -> Result<Option<String>, String> {
    let output = run_output("xdg-mime", &["query", "default", mime], "xdg-mime query")?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    let value = String::from_utf8_lossy(&output.stdout).trim().to_string();
    Ok(if value.is_empty() { None } else { Some(value) })
}

pub(super) fn set_default(mime: &str, desktop_id: &str) -> Result<(), String> {
    let output = run_output("xdg-mime", &["default", desktop_id, mime], "xdg-mime default")?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    Err(if stderr.is_empty() {
        "xdg-mime default could not update the handler".to_string()
    } else {
        stderr
    })
}

pub(super) fn clear_default(mime: &str, our_desktop_id: &str) -> Result<(), String> {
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

pub(super) fn handler_exists(desktop_id: &str) -> bool {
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

pub(super) fn open_settings() -> Result<(), String> {
    let candidates: [(&str, &[&str]); 2] = [
        ("gnome-control-center", &["default-apps"]),
        ("systemsettings5", &["kcm_componentchooser"]),
    ];
    for (program, args) in candidates {
        if !find_in_path(program) {
            continue;
        }
        return spawn_program(program, args, "open system settings");
    }
    Err("Use your system's default apps settings to change the file handler.".to_string())
}
