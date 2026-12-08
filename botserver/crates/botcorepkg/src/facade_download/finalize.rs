use super::*;

/// #2763 — resolve the Zitadel role password: explicit operator env, else the
/// random value seeded in Vault, else a fresh random value for this run.
fn resolve_zitadel_password(from_env: Option<String>, from_vault: Option<String>) -> String {
    from_env
        .filter(|value| !value.is_empty())
        .or_else(|| from_vault.filter(|value| !value.is_empty()))
        .unwrap_or_else(|| crate::generate_random_string(32))
}

#[cfg(test)]
mod zitadel_password_tests {
    use super::resolve_zitadel_password;

    #[test]
    fn never_uses_a_fixed_literal() {
        assert_eq!(
            resolve_zitadel_password(Some("from-env".to_string()), Some("from-vault".to_string())),
            "from-env"
        );
        assert_eq!(
            resolve_zitadel_password(None, Some("from-vault".to_string())),
            "from-vault"
        );
        let first = resolve_zitadel_password(None, None);
        let second = resolve_zitadel_password(None, None);
        assert_ne!(first, second);
        assert_ne!(first, "zitadel");
    }
}


/// Installs a single binary from `temp_file` into `bin_path/name`.
///
/// When `preserve_source` is true the source file is copied instead of
/// moved, so a read-only bundled-installers directory is never modified.
pub fn install_binary(temp_file: &std::path::Path, bin_path: &std::path::Path, name: &str, preserve_source: bool) -> Result<()> {
    #[cfg(target_os = "windows")]
    let name = if !name.ends_with(".exe") {
        format!("{}.exe", name)
    } else {
        name.to_string()
    };
    #[cfg(not(target_os = "windows"))]
    let name = name.to_string();
    let final_path = bin_path.join(&name);
    if preserve_source {
        std::fs::copy(temp_file, &final_path)?;
    } else {
        std::fs::rename(temp_file, &final_path)?;
    }
    make_executable(&final_path)?;
    Ok(())
}

pub fn make_executable(path: &std::path::Path) -> Result<()> {
    #[cfg(unix)]
    {
        if let Err(e) = botlib::os::fs::get_permissions_manager().set_executable(path) {
            log::warn!("Could not make {} executable: {e}", path.display());
        }
    }
    #[cfg(windows)]
    {
        trace!("Skipping chmod on Windows for: {}", path.display());
    }
    Ok(())
}

/// Extract the password embedded in a resolved database URL. A failed lookup
/// is recoverable (callers then read the strict Vault field), so log the
/// context and fall back to an empty string instead of masking the error.
fn db_password_from_url(url_lookup: Result<String>, component: &str) -> String {
    match url_lookup {
        Ok(url) => parse_database_url(&url).1,
        Err(error) => {
            log::warn!(
                "Database URL unavailable for DB_PASSWORD in '{}', using empty string: {error}",
                component
            );
            String::new()
        }
    }
}

#[cfg(test)]
mod db_password_from_url_tests {
    use super::db_password_from_url;

    #[test]
    fn error_falls_back_to_empty_password() {
        assert_eq!(
            db_password_from_url(Err(anyhow::anyhow!("Vault unavailable")), "demo"),
            String::new()
        );
    }

    #[test]
    fn ok_extracts_password_from_url() {
        assert_eq!(
            db_password_from_url(
                Ok("postgres://user:s3cret@dbhost:5432/generalbots".to_string()),
                "demo"
            ),
            "s3cret".to_string()
        );
    }
}

pub fn run_commands(commands: &[String], target: &str, component: &str, base_path: &std::path::Path, db_password_override: &str) -> Result<()> {
    run_commands_with_password(commands, target, component, base_path, db_password_override)
}

pub fn run_commands_with_password(
    commands: &[String], target: &str, component: &str,
    base_path: &std::path::Path, db_password_override: &str,
) -> Result<()> {
    let bin_path = if target == "local" {
        base_path.join("bin").join(component)
    } else {
        PathBuf::from("/opt/gbo/bin")
    };
    let data_path = if target == "local" {
        base_path.join("data").join(component)
    } else {
        PathBuf::from("/opt/gbo/data")
    };
    let conf_path = if target == "local" {
        base_path.join("conf")
    } else {
        PathBuf::from("/opt/gbo/conf")
    };
    let logs_path = if target == "local" {
        base_path.join("logs").join(component)
    } else {
        PathBuf::from("/opt/gbo/logs")
    };
    let db_password = if !commands.iter().any(|cmd| cmd.contains("{{DB_PASSWORD}}")) {
        String::new()
    } else if let Some(password) = crate::db_utils::bootstrap_db_password() {
        // #3242 — Vault `secret/gbo/tables` field `password`; the retired
        // `BOOTSTRAP_DB_PASSWORD` variable is not a source.
        password
    } else if !db_password_override.is_empty() {
        db_password_override.to_string()
    } else {
        let url_result = get_database_url_sync();
        let url_error = url_result.as_ref().err().map(|error| error.to_string());
        let from_url = db_password_from_url(url_result, component);
        // Diagnostics only — never log the password value. The CI first-run
        // rendered PGPASSWORD='' even though Vault had a seeded credential.
        log::warn!(
            "DB_PASSWORD resolution for {component}: url_password_present={} url_error={:?}",
            !from_url.is_empty(),
            url_error
        );
        if from_url.is_empty() {
            // `get_database_url()` can be served from an env-derived cache
            // whose password is empty during first boot, even though Vault
            // already has the seeded credential. Read the strict Vault field
            // so installer SQL never runs with `PGPASSWORD=''`.
            match crate::db_utils::get_secret_value_strict_sync("secret/gbo/tables", "password") {
                Ok(password) => password,
                Err(error) => {
                    log::warn!(
                        "DB_PASSWORD strict Vault lookup failed for {component}: {error}"
                    );
                    String::new()
                }
            }
        } else {
            from_url
        }
    };
    // #2763 — the Zitadel role password must be resolved from Vault (or an
    // explicit operator override) before any SQL/shell command is rendered.
    // A Vault error is fatal: never fall back to a fixed or empty password.
    let zitadel_password = if commands
        .iter()
        .any(|cmd| cmd.contains(ZITADEL_PASSWORD_PLACEHOLDER))
    {
        zitadel_db_password().map_err(|error| {
            anyhow::anyhow!(
                "Cannot resolve Zitadel DB password for '{}' (Vault failure is fatal): {error}",
                component
            )
        })?
    } else {
        String::new()
    };
    // #3110 — certificate SANs name the tenant domain, which a static installer
    // command cannot know. Resolved once per command batch.
    let platform_domain = if commands
        .iter()
        .any(|cmd| cmd.contains("{{PLATFORM_DOMAIN}}"))
    {
        crate::infra_defaults::InfraDefaults::from_stack(base_path).platform_domain
    } else {
        String::new()
    };
    for cmd in commands {
        let rendered_cmd = cmd
            .replace("{{BIN_PATH}}", &bin_path.to_string_lossy())
            .replace("{{DATA_PATH}}", &data_path.to_string_lossy())
            .replace("{{CONF_PATH}}", &conf_path.to_string_lossy())
            .replace("{{LOGS_PATH}}", &logs_path.to_string_lossy())
            .replace("{{STACK_PATH}}", &base_path.to_string_lossy())
            .replace("{{PLATFORM_DOMAIN}}", &platform_domain)
            .replace("{{DATA_PATH_FWD}}", &data_path.to_string_lossy().replace('\\', "/"))
            .replace("{{DB_PASSWORD}}", &db_password)
            .replace(ZITADEL_PASSWORD_PLACEHOLDER, &zitadel_password);
        if target == "local" {
            trace!("Executing command: {}", rendered_cmd);
            #[cfg(target_os = "windows")]
            let cmd_result = {
                let wrapped = format!("\"{rendered_cmd}\"");
                let command = SafeCommand::new("cmd")
                    .and_then(|c| c.arg("/C"))
                    .and_then(|c| c.raw_shell_script_arg(&wrapped))
                    .map_err(|e| {
                        anyhow::anyhow!("Failed to build cmd command for '{}': {}", component, e)
                    })?
                    .allow_path(bin_path.clone());
                command
                    .working_dir(&bin_path)
                    .map_err(|e| {
                        anyhow::anyhow!("Failed to set working dir for '{}': {}", component, e)
                    })?
                    .execute()
                    .with_context(|| {
                        format!("Failed to execute command for '{}'", component)
                    })?
            };
            #[cfg(not(target_os = "windows"))]
            let cmd_result = {
                let cmd = SafeCommand::new("bash")
                    .and_then(|c| c.arg("-c"))
                    .and_then(|c| c.trusted_shell_script_arg(&rendered_cmd))
                    .and_then(|c| c.working_dir(&bin_path))
                    .map_err(|e| anyhow::anyhow!("Failed to build bash command: {}", e))?;
                cmd.execute().with_context(|| {
                    format!("Failed to execute command for component '{}'", component)
                })?
            };
            if !cmd_result.status.success() {
                // The wizard reports a component as installed after this
                // function returns, so a swallowed failure leaves it waiting
                // for a service that can never start. Echo the reason to
                // stderr (provisioning logs capture it) and fail unless the
                // registry marked the command as best-effort (`|| true`).
                let stderr = String::from_utf8_lossy(&cmd_result.stderr);
                let stderr: String = stderr.trim().chars().take(600).collect();
                let display_cmd =
                    redact_secret(&redact_secret(&rendered_cmd, &db_password), &zitadel_password);
                eprintln!(
                    "installer: command failed for component '{}' (exit {:?})\n  command: {}\n  stderr: {}",
                    component,
                    cmd_result.status.code(),
                    display_cmd,
                    if stderr.is_empty() { "<empty>" } else { stderr.as_str() }
                );
                log::error!(
                    "Command failed for component '{}' (exit {:?}): {}\nCommand: {}",
                    component,
                    cmd_result.status.code(),
                    if stderr.is_empty() { "<empty>" } else { stderr.as_str() },
                    display_cmd
                );
                let command_is_best_effort = rendered_cmd.trim_end().ends_with("|| true")
                    || rendered_cmd.trim_end().ends_with("|| ver > nul");
                if !command_is_best_effort {
                    return Err(anyhow::anyhow!(
                        "'{}' failed while installing {} (exit {:?}): {}",
                        display_cmd,
                        component,
                        cmd_result.status.code(),
                        if stderr.is_empty() { "<no stderr>" } else { stderr.as_str() }
                    ));
                }
            }
        } else {
            exec_in_container(target, &rendered_cmd)?;
        }
    }
    Ok(())
}

/// Replaces the resolved database password in a command before it is printed
/// to the provisioning log or returned in an error message.
fn redact_secret(command: &str, secret: &str) -> String {
    if secret.is_empty() {
        command.to_string()
    } else {
        command.replace(secret, "***")
    }
}
