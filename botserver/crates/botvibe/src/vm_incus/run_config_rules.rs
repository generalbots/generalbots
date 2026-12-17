//! Run override validation and systemd command rendering (#4521).

use serde_json::Value;

use super::{is_safe_entry, RunConfig};

pub(crate) fn normalize_rel_dir(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().trim_end_matches('/');
    let normalized = trimmed.strip_prefix("./").unwrap_or(trimmed);
    if normalized.is_empty() || normalized == "." {
        return Ok(".".to_string());
    }
    if !is_safe_entry(normalized) {
        return Err(format!("unsafe package/crate directory {raw:?}"));
    }
    Ok(normalized.to_string())
}

pub(crate) fn validate_start_command(command: &str) -> Result<(), String> {
    let trimmed = command.trim();
    if trimmed.is_empty() || trimmed.len() > 512 {
        return Err("start command must be 1-512 characters".to_string());
    }
    if trimmed.chars().any(|ch| {
        ch.is_control()
            || matches!(
                ch,
                '%' | '$'
                    | ';'
                    | '&'
                    | '|'
                    | '<'
                    | '>'
                    | '('
                    | ')'
                    | '{'
                    | '}'
                    | '`'
                    | '\\'
                    | '"'
                    | '\''
                    | '!'
                    | '#'
                    | '*'
                    | '?'
                    | '['
                    | ']'
                    | '~'
            )
    }) {
        return Err("start command contains unsupported characters".to_string());
    }
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    let Some(first) = tokens.first() else {
        return Err("start command is empty".to_string());
    };
    let first_ok = matches!(
        *first,
        "cargo"
            | "node"
            | "npm"
            | "python"
            | "python3"
            | "/usr/bin/cargo"
            | "/usr/bin/node"
            | "/usr/bin/npm"
            | "/usr/bin/python3"
    ) || first.starts_with("./")
        || first.starts_with("/opt/vibe/app/");
    if !first_ok {
        return Err(format!(
            "start command '{first}' is not an allowed executable"
        ));
    }
    if tokens
        .iter()
        .any(|token| token.split('/').any(|part| part == ".."))
    {
        return Err("start command must not traverse outside the app directory".to_string());
    }
    Ok(())
}

pub(crate) fn validate_run_config(config: &RunConfig) -> Result<(), String> {
    if let Some(dir) = config.package_dir.as_deref() {
        normalize_rel_dir(dir)?;
    }
    if let Some(entry) = config.entry.as_deref() {
        let trimmed = entry.trim().trim_end_matches('/');
        if trimmed != "." && !is_safe_entry(trimmed) {
            return Err(format!("unsafe entry override {entry:?}"));
        }
    }
    if let Some(command) = config.start_command.as_deref() {
        validate_start_command(command)?;
    }
    Ok(())
}

pub(crate) fn start_command_exec_line(
    command: &str,
    working_dir: Option<&str>,
) -> Result<String, String> {
    validate_start_command(command)?;
    let dir = match working_dir {
        Some(raw) => normalize_rel_dir(raw)?,
        None => ".".to_string(),
    };
    let mut tokens = command.trim().split_whitespace();
    let first = tokens
        .next()
        .ok_or_else(|| "start command is empty".to_string())?;
    let app_root = if dir == "." {
        "/opt/vibe/app".to_string()
    } else {
        format!("/opt/vibe/app/{dir}")
    };
    let program = match first {
        "cargo" | "/usr/bin/cargo" | "/usr/local/bin/cargo" => "/usr/bin/cargo".to_string(),
        "node" | "/usr/bin/node" => "/usr/bin/node".to_string(),
        "npm" | "/usr/bin/npm" => "/usr/bin/npm".to_string(),
        "python" | "python3" | "/usr/bin/python3" => "/usr/bin/python3".to_string(),
        other if other.starts_with("/opt/vibe/app/") => other.to_string(),
        other if other.starts_with("./") || other.contains('/') => {
            let rel = other.strip_prefix("./").unwrap_or(other);
            if !is_safe_entry(rel) {
                return Err(format!("unsafe start command executable {other:?}"));
            }
            format!("{app_root}/{rel}")
        }
        other => return Err(format!("unsupported start command executable '{other}'")),
    };
    if !program.starts_with("/opt/vibe/app/")
        && !matches!(
            program.as_str(),
            "/usr/bin/cargo" | "/usr/bin/node" | "/usr/bin/npm" | "/usr/bin/python3"
        )
    {
        return Err(format!("unsafe start command executable {program:?}"));
    }
    let mut line = format!("ExecStart={}", program.replace('%', "%%"));
    for arg in tokens {
        line.push(' ');
        line.push_str(&arg.replace('%', "%%"));
    }
    Ok(line)
}

impl RunConfig {
    /// Build the run overrides from a project framework and payload object.
    pub(crate) fn from_parts(framework: Option<String>, payload: &Value) -> Self {
        let run = payload.get("run");
        Self {
            framework: framework.or_else(|| payload_string(payload, &["framework"])),
            entry: payload_string(payload, &["entry", "entry_point", "entrypoint"])
                .or_else(|| run.and_then(|v| payload_string(v, &["entry", "entry_point"]))),
            package_dir: payload_string(
                payload,
                &[
                    "package_dir",
                    "crate_dir",
                    "working_dir",
                    "service_dir",
                    "workspace_dir",
                ],
            )
            .or_else(|| {
                run.and_then(|v| {
                    payload_string(v, &["package_dir", "crate_dir", "working_dir", "service_dir"])
                })
            }),
            start_command: payload_string(payload, &["start_command", "start_cmd", "run_command"])
                .or_else(|| {
                    run.and_then(|v| payload_string(v, &["start_command", "start_cmd", "run_command"]))
                }),
        }
    }
}

fn payload_string(payload: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        payload
            .get(*key)
            .and_then(|value| value.as_str())
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(ToString::to_string)
    })
}
