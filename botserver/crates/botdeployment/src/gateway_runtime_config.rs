//! Validation and shell-safe rendering of Vibe run overrides (#4521).

use super::RuntimeOverrides;

pub(super) fn validate_runtime_path(name: &str, value: &str) -> Result<(), String> {
    if value.is_empty()
        || value.len() > 512
        || value.starts_with('/')
        || value.contains('\\')
        || value
            .chars()
            .any(|c| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '/' | '-')))
        || value
            .split('/')
            .any(|part| part.is_empty() || part == "..")
    {
        return Err(format!("invalid {name}: rejected at script boundary"));
    }
    Ok(())
}

fn validate_start_command(command: &str) -> Result<(), String> {
    if command.is_empty() || command.len() > 512 {
        return Err("invalid start_command: rejected at script boundary".to_string());
    }
    if command.chars().any(|c| {
        c.is_control()
            || matches!(
                c,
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
        return Err("invalid start_command: rejected at script boundary".to_string());
    }
    let tokens: Vec<&str> = command.split_whitespace().collect();
    let Some(first) = tokens.first() else {
        return Err("invalid start_command: rejected at script boundary".to_string());
    };
    let allowed = matches!(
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
        || first.starts_with("/opt/app/");
    if !allowed
        || tokens
            .iter()
            .any(|token| token.split('/').any(|part| part == ".."))
    {
        return Err("invalid start_command: rejected at script boundary".to_string());
    }
    Ok(())
}

fn shell_single_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

pub(super) fn runtime_config_lines(overrides: &RuntimeOverrides) -> Result<String, String> {
    let raw_dir = overrides.package_dir.as_deref().unwrap_or("").trim();
    let package_dir = if raw_dir == "." { "" } else { raw_dir };
    if !package_dir.is_empty() {
        validate_runtime_path("package_dir", package_dir)?;
    }
    let entry = overrides.entry.as_deref().unwrap_or("").trim();
    if !entry.is_empty() {
        validate_runtime_path("entry", entry)?;
    }
    let start_command = overrides.start_command.as_deref().unwrap_or("").trim();
    if !start_command.is_empty() {
        validate_start_command(start_command)?;
    }
    Ok(format!(
        "PACKAGE_DIR={}\nENTRY={}\nSTART_COMMAND={}",
        shell_single_quote(package_dir),
        shell_single_quote(entry),
        shell_single_quote(start_command)
    ))
}
