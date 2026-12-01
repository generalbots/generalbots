use std::path::PathBuf;

#[cfg(windows)]
use botlib::security::SafeCommand;

use crate::os_abstraction::{OsAbstraction, Platform};

/// Windows-specific operating system abstraction.
pub struct WindowsAbstraction;

impl OsAbstraction for WindowsAbstraction {
    fn platform(&self) -> Platform {
        Platform::Windows
    }

    fn is_admin(&self) -> bool {
        #[cfg(windows)]
        {
            SafeCommand::new("whoami")
                .and_then(|c| c.arg("/groups"))
                .ok()
                .and_then(|c| c.execute().ok())
                .map(|o| {
                    let s = String::from_utf8_lossy(&o.stdout);
                    s.contains("S-1-16-12288")
                })
                .unwrap_or(false)
        }
        #[cfg(not(windows))]
        {
            false
        }
    }

    fn set_permissions(&self, path: &std::path::Path, mode: u32) -> Result<(), String> {
        #[cfg(windows)]
        {
            let path_str = path.to_string_lossy();
            let mode_str = format!("{:03o}", mode);

            let mut args = vec![path_str.as_ref(), "/grant", "Everyone:R"];
            if mode & 0o200 != 0 {
                args[2] = "Everyone:RW";
            }
            if mode & 0o100 != 0 {
                args[2] = "Everyone:RX";
            }
            if mode & 0o400 != 0 {
                args[2] = "Everyone:R";
            }
            if mode & 0o700 == 0o700 {
                args[2] = "Everyone:F";
            }

            let output = SafeCommand::new("icacls")
                .and_then(|c| {
                    args.iter()
                        .try_fold(c, |cmd, arg| cmd.trusted_arg(arg))
                })
                .and_then(|c| c.execute())
                .map_err(|e| format!("icacls execution failed: {e}"))?;

            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                return Err(format!("icacls failed: {stderr}"));
            }

            match mode & 0o777 {
                0o644 | 0o600 | 0o400 => {
                    let inherit = SafeCommand::new("icacls")
                        .and_then(|c| c.trusted_arg(path_str.as_ref()))
                        .and_then(|c| c.arg("/inheritance:r"))
                        .and_then(|c| c.execute());
                    if let Ok(o) = inherit {
                        if !o.status.success() {
                            let stderr = String::from_utf8_lossy(&o.stderr);
                            log::warn!("icacls /inheritance:r warning: {stderr}");
                        }
                    }
                }
                _ => {}
            }

            log::debug!("set_permissions({}, {}) via icacls", path_str, mode_str);
            Ok(())
        }
        #[cfg(not(windows))]
        {
            log::debug!("set_permissions unavailable: path={path:?}, mode={mode:?}");
            Err("set_permissions not supported on this platform".to_string())
        }
    }

    fn set_executable(&self, path: &std::path::Path) -> Result<(), String> {
        #[cfg(windows)]
        {
            let path_str = path.to_string_lossy();
            let output = SafeCommand::new("icacls")
                .and_then(|c| c.trusted_arg(path_str.as_ref()))
                .and_then(|c| c.arg("/grant"))
                .and_then(|c| c.arg("Everyone:RX"))
                .and_then(|c| c.execute())
                .map_err(|e| format!("icacls execution failed: {e}"))?;

            if output.status.success() {
                Ok(())
            } else {
                let stderr = String::from_utf8_lossy(&output.stderr);
                Err(format!("icacls /grant Everyone:RX failed: {stderr}"))
            }
        }
        #[cfg(not(windows))]
        {
            log::debug!("set_executable unavailable: path={path:?}");
            Err("set_executable not supported on this platform".to_string())
        }
    }

    fn set_readonly_owner(&self, path: &std::path::Path) -> Result<(), String> {
        #[cfg(windows)]
        {
            let sid = SafeCommand::new("whoami")
                .and_then(|c| c.arg("/user"))
                .and_then(|c| c.arg("/fo"))
                .and_then(|c| c.arg("csv"))
                .and_then(|c| c.arg("/nh"))
                .ok()
                .and_then(|c| c.execute().ok())
                .and_then(|o| sid_from_whoami_csv(&String::from_utf8_lossy(&o.stdout)));
            let domain = std::env::var("USERDOMAIN").ok();
            let user = std::env::var("USERNAME").ok();
            // Removing inheritance without granting the current user would
            // lock the app out of its own file: leave it unchanged instead.
            let account = current_user_account(sid.as_deref(), domain.as_deref(), user.as_deref())
                .ok_or_else(|| {
                    "icacls set_readonly_owner: current user unknown, permissions left unchanged"
                        .to_string()
                })?;
            let path_str = path.to_string_lossy();
            let disable_inherit = SafeCommand::new("icacls")
                .and_then(|c| c.trusted_arg(path_str.as_ref()))
                .and_then(|c| {
                    owner_only_args(&account)
                        .iter()
                        .try_fold(c, |cmd, arg| cmd.trusted_arg(arg))
                })
                .and_then(|c| c.execute())
                .map_err(|e| format!("icacls execution failed: {e}"))?;

            if disable_inherit.status.success() {
                Ok(())
            } else {
                let stderr = String::from_utf8_lossy(&disable_inherit.stderr);
                Err(format!("icacls set_readonly_owner failed: {stderr}"))
            }
        }
        #[cfg(not(windows))]
        {
            log::debug!("set_readonly_owner unavailable: path={path:?}");
            Err("set_readonly_owner not supported on this platform".to_string())
        }
    }

    fn default_data_dir(&self) -> PathBuf {
        #[cfg(windows)]
        {
            dirs::data_dir()
                .map(|p| p.join("GeneralBots"))
                .unwrap_or_else(|| PathBuf::from("C:\\ProgramData\\GeneralBots"))
        }
        #[cfg(not(windows))]
        {
            PathBuf::from("/opt/gbo/data")
        }
    }

    fn default_config_dir(&self) -> PathBuf {
        #[cfg(windows)]
        {
            dirs::config_dir()
                .map(|p| p.join("GeneralBots"))
                .unwrap_or_else(|| PathBuf::from("C:\\ProgramData\\GeneralBots\\conf"))
        }
        #[cfg(not(windows))]
        {
            PathBuf::from("/opt/gbo/conf")
        }
    }

    fn shell_command(&self) -> (&'static str, &'static str) {
        ("cmd", "/c")
    }

    fn process_grep_command(&self) -> &'static str {
        "tasklist"
    }
}

/// The current user's SID from `whoami /user /fo csv /nh`, whose output is
/// `"DOMAIN\user","S-1-5-21-..."` in every Windows language.
#[cfg(any(windows, test))]
fn sid_from_whoami_csv(out: &str) -> Option<String> {
    let line = out.lines().find(|l| !l.trim().is_empty())?;
    let sid = line.rsplit(',').next()?.trim().trim_matches('"');
    let well_formed = sid.starts_with("S-1-")
        && sid.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    well_formed.then(|| sid.to_string())
}

/// The icacls account of the current user: `*SID` when known, otherwise
/// `DOMAIN\user` (or `user`) from the environment; `None` when unknown.
#[cfg(any(windows, test))]
fn current_user_account(sid: Option<&str>, domain: Option<&str>, user: Option<&str>) -> Option<String> {
    fn present(v: Option<&str>) -> Option<&str> {
        v.map(str::trim).filter(|s| !s.is_empty())
    }
    if let Some(sid) = present(sid) {
        return Some(format!("*{sid}"));
    }
    let user = present(user)?;
    Some(match present(domain) {
        Some(domain) => format!("{domain}\\{user}"),
        None => user.to_string(),
    })
}

/// icacls arguments after the path for an owner-only file: inheritance
/// removed, full control for the current user, for SYSTEM and for the
/// Administrators group (well-known SIDs, language-independent).
#[cfg(any(windows, test))]
fn owner_only_args(account: &str) -> Vec<String> {
    vec![
        "/inheritance:r".to_string(),
        "/grant:r".to_string(),
        format!("{account}:F"),
        "*S-1-5-18:F".to_string(),
        "*S-1-5-32-544:F".to_string(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os_abstraction::get_abstraction;

    #[test]
    fn sid_is_read_from_whoami_csv() {
        let out = "\"desktop-1\\maria\",\"S-1-5-21-1111-2222-3333-1001\"\r\n";
        assert_eq!(sid_from_whoami_csv(out).as_deref(), Some("S-1-5-21-1111-2222-3333-1001"));
        assert_eq!(sid_from_whoami_csv("\r\n\"a\\b\",\"S-1-5-18\"").as_deref(), Some("S-1-5-18"));
        assert!(sid_from_whoami_csv("").is_none());
        assert!(sid_from_whoami_csv("\"a\\b\",\"not a sid\"").is_none());
        assert!(sid_from_whoami_csv("ERRO: acesso negado").is_none());
    }

    #[test]
    fn current_user_prefers_the_sid_then_the_names() {
        assert_eq!(
            current_user_account(Some("S-1-5-21-1-2-3-1001"), Some("PC"), Some("maria")).as_deref(),
            Some("*S-1-5-21-1-2-3-1001")
        );
        assert_eq!(current_user_account(None, Some("PC"), Some("maria")).as_deref(), Some("PC\\maria"));
        assert_eq!(current_user_account(Some(" "), Some(""), Some("maria")).as_deref(), Some("maria"));
        assert!(current_user_account(None, Some("PC"), None).is_none());
        assert!(current_user_account(None, None, Some("  ")).is_none());
    }

    #[test]
    fn owner_only_args_never_name_a_localized_account() {
        let args = owner_only_args("*S-1-5-21-1-2-3-1001");
        assert_eq!(
            args,
            vec!["/inheritance:r", "/grant:r", "*S-1-5-21-1-2-3-1001:F", "*S-1-5-18:F", "*S-1-5-32-544:F"]
        );
        assert!(!args.iter().any(|a| a.contains("Administrator:")));
    }

    #[test]
    fn test_windows_platform() {
        let abs = WindowsAbstraction;
        assert_eq!(abs.platform(), Platform::Windows);
    }

    #[test]
    fn test_windows_default_dirs() {
        let abs = WindowsAbstraction;
        let data = abs.default_data_dir();
        let config = abs.default_config_dir();
        assert!(!data.as_os_str().is_empty());
        assert!(!config.as_os_str().is_empty());
    }

    #[test]
    fn test_windows_shell_command() {
        let abs = WindowsAbstraction;
        assert_eq!(abs.shell_command(), ("cmd", "/c"));
        assert_eq!(abs.process_grep_command(), "tasklist");
    }

    #[test]
    fn test_get_abstraction_on_windows() {
        let abs = get_abstraction();
        if cfg!(target_os = "windows") {
            assert_eq!(abs.platform(), Platform::Windows);
        }
    }

    #[test]
    fn test_set_permissions_no_crash() {
        let abs = WindowsAbstraction;
        let tmp = std::env::temp_dir().join("windows_perms_test");
        let _ = std::fs::write(&tmp, b"test");
        let result = abs.set_permissions(&tmp, 0o644);
        if cfg!(windows) {
            assert!(result.is_ok());
        } else {
            assert!(result.is_err());
        }
        let _ = std::fs::remove_file(&tmp);
    }
}
