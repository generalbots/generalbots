//! Operating-system runner for file associations.
//!
//! Linux uses `xdg-mime` directly. Windows and macOS never write protected OS
//! default choices: they query the real current handler, verify our own
//! Open With registration exists, and hand default changes to the OS chooser
//! for explicit user consent (`requires_consent`).

mod linux;
mod macos;
mod windows;

#[cfg(test)]
pub(super) use macos::{macos_bundle_id_for_desktop_id, parse_macos_default};
#[cfg(test)]
pub(super) use windows::{parse_reg_query, windows_progid};

use super::catalog::{format_for_mime, Format};

pub trait Runner {
    fn available(&self) -> bool;
    fn unavailable_reason(&self) -> String;
    fn query_default(&self, mime: &str) -> Result<Option<String>, String>;
    fn set_default(&self, mime: &str, desktop_id: &str) -> Result<(), String>;
    fn clear_default(&self, mime: &str, our_desktop_id: &str) -> Result<(), String>;
    fn handler_exists(&self, desktop_id: &str) -> bool;
    fn open_settings(&self) -> Result<(), String>;

    /// True when the platform requires explicit confirmation in its own
    /// chooser before a default changes (Windows Default Apps, macOS Open With).
    fn requires_consent(&self) -> bool {
        false
    }

    /// Guidance shown for a `pending` result.
    fn consent_message(&self) -> Option<String> {
        None
    }

    fn query_format(&self, format: &Format) -> Result<Option<String>, String> {
        self.query_default(format.mime)
    }

    fn set_format(&self, format: &Format, desktop_id: &str) -> Result<(), String> {
        self.set_default(format.mime, desktop_id)
    }

    fn clear_format(&self, format: &Format, our_desktop_id: &str) -> Result<(), String> {
        self.clear_default(format.mime, our_desktop_id)
    }
}

pub struct SystemRunner;

pub(super) fn find_in_path(name: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|dir| dir.join(name).is_file()))
        .unwrap_or(false)
}

pub(super) fn run_output(
    program: &str,
    args: &[&str],
    label: &str,
) -> Result<std::process::Output, String> {
    let mut command = crate::desktop::safe_command::SafeCommand::new(program)
        .map_err(|e| format!("{label}: {e}"))?;
    for arg in args {
        command = command.arg(arg).map_err(|e| format!("{label}: {e}"))?;
    }
    command
        .output()
        .map_err(|e| format!("{label} failed: {e}"))
}

pub(super) fn spawn_program(program: &str, args: &[&str], label: &str) -> Result<(), String> {
    let mut command = crate::desktop::safe_command::SafeCommand::new(program)
        .map_err(|e| format!("{label}: {e}"))?;
    for arg in args {
        command = command.arg(arg).map_err(|e| format!("{label}: {e}"))?;
    }
    command
        .spawn()
        .map_err(|e| format!("{label}: {e}"))?;
    Ok(())
}

impl Runner for SystemRunner {
    fn available(&self) -> bool {
        if cfg!(target_os = "linux") {
            find_in_path("xdg-mime")
        } else if cfg!(target_os = "windows") {
            find_in_path("reg")
        } else if cfg!(target_os = "macos") {
            find_in_path("plutil")
        } else {
            false
        }
    }

    fn unavailable_reason(&self) -> String {
        if cfg!(target_os = "linux") {
            "The xdg-mime utility is not installed. Install xdg-utils or use your system's default apps settings.".to_string()
        } else if cfg!(target_os = "windows") {
            "The Windows registry query utility is unavailable. Open Default Apps in system settings.".to_string()
        } else if cfg!(target_os = "macos") {
            "The macOS preferences utility is unavailable. Use Finder Get Info → Open With → Change All.".to_string()
        } else {
            "This platform's default-app chooser is managed in system settings.".to_string()
        }
    }

    fn requires_consent(&self) -> bool {
        cfg!(any(target_os = "windows", target_os = "macos"))
    }

    fn consent_message(&self) -> Option<String> {
        if cfg!(target_os = "windows") {
            Some("Confirm General Bots in Windows Default Apps; Windows keeps the previous default until you choose.".to_string())
        } else if cfg!(target_os = "macos") {
            Some("Confirm in Finder Get Info → Open With → Change All; macOS keeps the previous default until you choose.".to_string())
        } else {
            None
        }
    }

    fn query_default(&self, mime: &str) -> Result<Option<String>, String> {
        if cfg!(target_os = "linux") {
            return linux::query_default(mime);
        }
        if let Some(format) = format_for_mime(mime) {
            return self.query_format(format);
        }
        Err(self.unavailable_reason())
    }

    fn query_format(&self, format: &Format) -> Result<Option<String>, String> {
        if cfg!(target_os = "windows") {
            if !self.available() {
                return Err(self.unavailable_reason());
            }
            return windows::query_default(format);
        }
        if cfg!(target_os = "macos") {
            if !self.available() {
                return Err(self.unavailable_reason());
            }
            return macos::query_default(format);
        }
        self.query_default(format.mime)
    }

    fn set_default(&self, mime: &str, desktop_id: &str) -> Result<(), String> {
        if cfg!(target_os = "linux") {
            return linux::set_default(mime, desktop_id);
        }
        if let Some(format) = format_for_mime(mime) {
            return self.set_format(format, desktop_id);
        }
        Err(self.unavailable_reason())
    }

    fn set_format(&self, format: &Format, desktop_id: &str) -> Result<(), String> {
        if cfg!(target_os = "linux") {
            return linux::set_default(format.mime, desktop_id);
        }
        if !self.available() {
            return Err(self.unavailable_reason());
        }
        if !self.handler_exists(desktop_id) {
            return Err("General Bots is not registered as an Open With handler for this format yet.".to_string());
        }
        Ok(())
    }

    fn clear_default(&self, mime: &str, our_desktop_id: &str) -> Result<(), String> {
        if cfg!(target_os = "linux") {
            return linux::clear_default(mime, our_desktop_id);
        }
        if !self.available() {
            return Err(self.unavailable_reason());
        }
        Ok(())
    }

    fn clear_format(&self, format: &Format, our_desktop_id: &str) -> Result<(), String> {
        if cfg!(target_os = "linux") {
            return linux::clear_default(format.mime, our_desktop_id);
        }
        self.clear_default(format.mime, our_desktop_id)
    }

    fn handler_exists(&self, desktop_id: &str) -> bool {
        if cfg!(target_os = "linux") {
            linux::handler_exists(desktop_id)
        } else if cfg!(target_os = "windows") {
            windows::handler_exists(desktop_id)
        } else if cfg!(target_os = "macos") {
            macos::handler_exists(desktop_id)
        } else {
            false
        }
    }

    fn open_settings(&self) -> Result<(), String> {
        if cfg!(target_os = "linux") {
            return linux::open_settings();
        }
        if cfg!(target_os = "windows") {
            return spawn_program(
                "explorer",
                &["ms-settings:defaultapps?registeredAppUser=GeneralBots"],
                "open Windows Default Apps",
            );
        }
        if cfg!(target_os = "macos") {
            return spawn_program(
                "open",
                &["x-apple.systempreferences:com.apple.ExtensionsPreferences"],
                "open macOS Extensions settings",
            );
        }
        Err(self.unavailable_reason())
    }
}
