//! Windows file-association queries (read-only) and Default Apps handoff.
//!
//! Protected `UserChoice` hashes are never read for writing or modified; we
//! only query the current ProgId and point the person at Windows Default Apps
//! for explicit consent.

use super::super::catalog::{
    format_for_ext, target_desktop_id, Format, FORMATS,
};
use super::run_output;

pub(super) fn windows_progid(format: &Format) -> String {
    format!("GeneralBots.{}", format.ext)
}

/// Parse the value line of `reg query` output. Never invents a value.
pub(super) fn parse_reg_query(output: &str, value_name: &str) -> Option<String> {
    let wanted_default = value_name.eq_ignore_ascii_case("(Default)");
    for line in output.lines() {
        let trimmed = line.trim();
        let Some(pos) = trimmed.find("REG_SZ") else {
            continue;
        };
        let name = trimmed[..pos].trim();
        let matches = if wanted_default {
            name.eq_ignore_ascii_case("(Default)")
        } else {
            name.eq_ignore_ascii_case(value_name)
        };
        if !matches {
            continue;
        }
        let value = trimmed[pos + "REG_SZ".len()..].trim();
        return if value.is_empty() {
            None
        } else {
            Some(value.to_string())
        };
    }
    None
}

pub(super) fn is_safe_registry_token(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'))
}

fn reg_query(key: &str, value_name: &str) -> Result<Option<String>, String> {
    let output = run_output("reg", &["query", key, "/v", value_name], "reg query")?;
    if !output.status.success() {
        return Ok(None);
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(parse_reg_query(&stdout, value_name))
}

fn default_value(key: &str) -> Result<Option<String>, String> {
    let output = run_output("reg", &["query", key, "/ve"], "reg query")?;
    if !output.status.success() {
        return Ok(None);
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(parse_reg_query(&stdout, "(Default)"))
}

fn key_exists(key: &str) -> bool {
    run_output("reg", &["query", key], "reg query")
        .map(|output| output.status.success())
        .unwrap_or(false)
}

fn class_key_exists(name: &str) -> bool {
    key_exists(&format!("HKCU\\Software\\Classes\\{name}"))
        || key_exists(&format!("HKLM\\Software\\Classes\\{name}"))
}

fn normalize_handler(value: &str, format: &Format) -> String {
    if value == windows_progid(format) {
        return target_desktop_id(format.target);
    }
    if let Some(ext) = value.strip_prefix("GeneralBots.") {
        if let Some(row) = format_for_ext(ext) {
            return target_desktop_id(row.target);
        }
    }
    value.to_string()
}

pub(super) fn query_default(format: &Format) -> Result<Option<String>, String> {
    let ext = format.ext;
    let user_choice = format!(
        "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FileExts\\.{ext}\\UserChoice"
    );
    let current = match reg_query(&user_choice, "ProgId")? {
        Some(progid) => Some(progid),
        None => match default_value(&format!("HKCU\\Software\\Classes\\.{ext}"))? {
            Some(value) => Some(value),
            None => default_value(&format!("HKLM\\Software\\Classes\\.{ext}"))?,
        },
    };
    Ok(current.map(|handler| normalize_handler(&handler, format)))
}

pub(super) fn handler_exists(desktop_id: &str) -> bool {
    let candidate = desktop_id.strip_suffix(".desktop").unwrap_or(desktop_id);
    if let Some(app_id) = candidate.strip_prefix("org.generalbots.desktop.app.") {
        let registered = FORMATS.iter().any(|row| {
            row.target == app_id && row.available && class_key_exists(&windows_progid(row))
        });
        if registered {
            return true;
        }
        return class_key_exists("Applications\\generalbots.exe");
    }
    if !is_safe_registry_token(candidate) {
        return false;
    }
    class_key_exists(candidate)
}
