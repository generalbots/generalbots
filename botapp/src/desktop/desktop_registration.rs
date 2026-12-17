//! Desktop shortcut / menu registration for the first-run wizard (#4179).
//!
//! The Linux installer already registers entries. This module is the fallback
//! used by the wizard handoff for single-file/AppImage starts and the source
//! of truth for the summary shown on the wizard finish screen: one General
//! Bots group with a launcher and one entry per catalog app, one desktop
//! shortcut, and a manifest of owned artifacts. Windows/macOS registration is
//! performed by their installer scripts; the summary reports it honestly.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

const APPS_TSV: &str = include_str!("../../../desktop/linux/apps.tsv");
const FORMATS_TSV: &str = include_str!("../../../desktop/linux/file-formats.tsv");
const LAUNCHER_DESKTOP_ID: &str = "org.generalbots.desktop.Launcher.desktop";

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct DesktopRegistrationSummary {
    pub group_name: String,
    pub group_path: String,
    pub launcher_path: String,
    pub desktop_shortcut: String,
    pub manifest_path: String,
    pub platform: String,
    pub registered: bool,
    pub icons_ready: bool,
    pub manual_step: String,
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

fn home_dir() -> PathBuf {
    env_path("HOME")
        .or_else(|| env_path("USERPROFILE"))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn linux_data_home() -> PathBuf {
    env_path("XDG_DATA_HOME").unwrap_or_else(|| home_dir().join(".local").join("share"))
}

fn linux_config_home() -> PathBuf {
    env_path("XDG_CONFIG_HOME").unwrap_or_else(|| home_dir().join(".config"))
}

fn linux_state_home() -> PathBuf {
    env_path("XDG_STATE_HOME").unwrap_or_else(|| home_dir().join(".local").join("state"))
}

fn linux_desktop_dir() -> PathBuf {
    let config = linux_config_home().join("user-dirs.dirs");
    if let Ok(raw) = fs::read_to_string(config) {
        for line in raw.lines() {
            if let Some(value) = line.trim().strip_prefix("XDG_DESKTOP_DIR=") {
                let value = value.trim_matches('"').replace("$HOME", &home_dir().to_string_lossy());
                if !value.is_empty() {
                    return PathBuf::from(value);
                }
            }
        }
    }
    home_dir().join("Desktop")
}

fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn summary() -> DesktopRegistrationSummary {
    let platform = std::env::consts::OS.to_string();
    match platform.as_str() {
        "windows" => {
            let programs = env_path("APPDATA")
                .unwrap_or_else(|| home_dir().join("AppData").join("Roaming"))
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
                .join("General Bots");
            let desktop = home_dir().join("Desktop").join("General Bots.lnk");
            let manifest = env_path("LOCALAPPDATA")
                .unwrap_or_else(|| home_dir().join("AppData").join("Local"))
                .join("GeneralBots")
                .join("desktop-artifacts.tsv");
            DesktopRegistrationSummary {
                group_name: "General Bots".to_string(),
                group_path: programs.to_string_lossy().into_owned(),
                launcher_path: programs.join("General Bots.lnk").to_string_lossy().into_owned(),
                desktop_shortcut: desktop.to_string_lossy().into_owned(),
                manifest_path: manifest.to_string_lossy().into_owned(),
                platform,
                registered: false,
                icons_ready: false,
                manual_step: String::new(),
            }
        }
        "macos" => {
            let applications = if Path::new("/Applications").metadata().map(|m| m.permissions().readonly()).unwrap_or(true) {
                home_dir().join("Applications")
            } else {
                PathBuf::from("/Applications")
            };
            let group = applications.join("General Bots");
            let desktop = home_dir().join("Desktop").join("General Bots");
            let manifest = home_dir()
                .join("Library")
                .join("Application Support")
                .join("GeneralBots")
                .join("desktop-artifacts.tsv");
            DesktopRegistrationSummary {
                group_name: "General Bots".to_string(),
                group_path: group.to_string_lossy().into_owned(),
                launcher_path: group.join("General Bots.app").to_string_lossy().into_owned(),
                desktop_shortcut: desktop.to_string_lossy().into_owned(),
                manifest_path: manifest.to_string_lossy().into_owned(),
                platform,
                registered: false,
                icons_ready: false,
                manual_step: String::new(),
            }
        }
        _ => {
            let app_dir = linux_data_home().join("applications");
            let launcher = app_dir.join(LAUNCHER_DESKTOP_ID);
            let shortcut = linux_desktop_dir().join("General Bots.desktop");
            let manifest = linux_state_home()
                .join("general-bots")
                .join("desktop-artifacts.tsv");
            let icons_ready = exe_dir()
                .join("icons")
                .join("hicolor")
                .join("256x256")
                .join("apps")
                .join("general-bots.png")
                .is_file()
                || linux_data_home()
                    .join("icons")
                    .join("hicolor")
                    .join("256x256")
                    .join("apps")
                    .join("general-bots.png")
                    .is_file();
            DesktopRegistrationSummary {
                group_name: "General Bots".to_string(),
                group_path: app_dir.to_string_lossy().into_owned(),
                launcher_path: launcher.to_string_lossy().into_owned(),
                desktop_shortcut: shortcut.to_string_lossy().into_owned(),
                manifest_path: manifest.to_string_lossy().into_owned(),
                platform,
                registered: false,
                icons_ready,
                manual_step: String::new(),
            }
        }
    }
}

pub fn current() -> DesktopRegistrationSummary {
    let mut info = summary();
    info.registered = Path::new(&info.launcher_path).exists()
        && Path::new(&info.desktop_shortcut).exists()
        && Path::new(&info.manifest_path).exists();
    if !info.registered && info.manual_step.is_empty() {
        info.manual_step = match info.platform.as_str() {
            "windows" => "Run install-desktop.ps1 from the installation folder.".to_string(),
            "macos" => "Run desktop/macos/install-desktop.sh for the installed app.".to_string(),
            _ => "Open General Bots from the desktop shortcut or run install.sh.".to_string(),
        };
    }
    info
}

fn desktop_quote(value: &str) -> String {
    let mut quoted = String::from("\"");
    for ch in value.chars() {
        match ch {
            '\\' => quoted.push_str("\\\\"),
            '"' => quoted.push_str("\\\""),
            '`' => quoted.push_str("\\`"),
            '$' => quoted.push_str("\\$"),
            other => quoted.push(other),
        }
    }
    quoted.push('"');
    quoted
}

fn mime_types_for(app_id: &str) -> String {
    let mut seen = Vec::new();
    for line in FORMATS_TSV.lines().skip(1) {
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 7 || parts[4] != app_id || parts[6] != "true" {
            continue;
        }
        let mime = parts[1];
        if !seen.iter().any(|value| value == mime) {
            seen.push(mime);
        }
    }
    seen.join(";")
}

fn desktop_entry(
    name: &str,
    comment: &str,
    exec_line: &str,
    path_for_exec: &Path,
    icon: &str,
    categories: &str,
    mime_types: &str,
    wm_class: &str,
    stable_id: &str,
) -> String {
    let mut out = String::new();
    out.push_str("[Desktop Entry]\nType=Application\nVersion=1.0\n");
    out.push_str(&format!("Name={name}\nComment={comment}\nExec={exec_line}\n"));
    out.push_str(&format!("Path={}\n", path_for_exec.display()));
    out.push_str(&format!("Icon={icon}\nTerminal=false\nCategories={categories}\n"));
    out.push_str(&format!("StartupWMClass={wm_class}\nX-GB-Stable-Id={stable_id}\n"));
    if !mime_types.is_empty() {
        out.push_str(&format!("MimeType={mime_types}\n"));
    }
    out
}

/// Register the user-scope Linux entries from the current executable. Safe to
/// repeat: the owned manifest is rewritten and stale entries from a previous
/// registration are removed first.
pub fn register_linux() -> Result<DesktopRegistrationSummary, String> {
    let exe = std::env::current_exe().map_err(|error| format!("resolve executable: {error}"))?;
    let exe_dir = exe.parent().unwrap_or_else(|| Path::new(".")).to_path_buf();
    let icon_source = exe_dir
        .join("icons")
        .join("hicolor")
        .join("256x256")
        .join("apps")
        .join("general-bots.png");
    if !icon_source.is_file() {
        return Err("desktop icons are not installed next to the executable yet".to_string());
    }
    let data_home = linux_data_home();
    let app_dir = data_home.join("applications");
    let icon_dir = data_home.join("icons").join("hicolor");
    let dir_dir = data_home.join("desktop-directories");
    let menu_dir = linux_config_home().join("menus").join("applications-merged");
    let desktop_dir = linux_desktop_dir();
    let manifest_dir = linux_state_home().join("general-bots");
    let manifest_path = manifest_dir.join("desktop-artifacts.tsv");
    let dirs = [
        app_dir.clone(),
        icon_dir.join("256x256").join("apps"),
        dir_dir.clone(),
        menu_dir.clone(),
        manifest_dir.clone(),
    ];
    for dir in &dirs {
        fs::create_dir_all(dir).map_err(|error| format!("create {}: {error}", dir.display()))?;
    }

    // Remove previously owned registration artifacts (never the install tree).
    if let Ok(raw) = fs::read_to_string(&manifest_path) {
        for line in raw.lines().skip(1) {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() >= 4 && parts[0] == "user" && parts[1] != "install-root" {
                let path = Path::new(parts[3]);
                if path.is_file() || path.is_symlink() {
                    let _ = fs::remove_file(path);
                }
            }
        }
    }

    let version = crate::build_info::version();
    let mut artifacts = String::from("scope\tstable_id\tversion\tpath\n");
    let mut track = |stable_id: &str, path: &Path| {
        artifacts.push_str(&format!(
            "user\t{stable_id}\t{version}\t{}\n",
            path.display()
        ));
    };

    let launcher_icon = icon_dir.join("256x256").join("apps").join("general-bots.png");
    fs::copy(&icon_source, &launcher_icon)
        .map_err(|error| format!("copy launcher icon: {error}"))?;
    track("icon-launcher", &launcher_icon);

    let launcher_exec = format!("{} --launcher", desktop_quote(&exe.to_string_lossy()));
    let launcher = app_dir.join(LAUNCHER_DESKTOP_ID);
    fs::write(
        &launcher,
        desktop_entry(
            "General Bots",
            "General Bots launcher",
            &launcher_exec,
            &exe_dir,
            "general-bots",
            "Office;Network;GeneralBots;",
            "",
            "general-bots",
            "desktop-launcher",
        ),
    )
    .map_err(|error| format!("write launcher entry: {error}"))?;
    track("desktop-launcher", &launcher);

    for line in APPS_TSV.lines().skip(1) {
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() != 4 {
            continue;
        }
        let (app_id, title, _route, category) = (parts[0], parts[1], parts[2], parts[3]);
        if !app_id
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
            || app_id.is_empty()
        {
            continue;
        }
        let icon_name = format!("general-bots-{app_id}");
        let svg = exe_dir
            .join("icons")
            .join("hicolor")
            .join("scalable")
            .join("apps")
            .join(format!("{icon_name}.svg"));
        if svg.is_file() {
            let dest = icon_dir.join("scalable").join("apps").join(format!("{icon_name}.svg"));
            if let Some(parent) = dest.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if fs::copy(&svg, &dest).is_ok() {
                track(&format!("icon-app-{app_id}"), &dest);
            }
        }
        let desktop_category = match category {
            "ai" | "business" | "office" | "dev" | "system" => {
                let mut chars = category.chars();
                match chars.next() {
                    Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                    None => "Office".to_string(),
                }
            }
            _ => "Office".to_string(),
        };
        let exec_line = format!(
            "{} --app {app_id}",
            desktop_quote(&exe.to_string_lossy())
        );
        let entry = app_dir.join(format!("org.generalbots.desktop.app.{app_id}.desktop"));
        fs::write(
            &entry,
            desktop_entry(
                &format!("General Bots — {title}"),
                &format!("Open {title} in General Bots"),
                &exec_line,
                &exe_dir,
                &icon_name,
                &format!("GeneralBots;{desktop_category};"),
                &mime_types_for(app_id),
                &format!("general-bots-{app_id}"),
                &format!("app-entry-{app_id}"),
            ),
        )
        .map_err(|error| format!("write entry for {app_id}: {error}"))?;
        track(&format!("app-entry-{app_id}"), &entry);
    }

    let directory = dir_dir.join("general-bots.directory");
    fs::write(
        &directory,
        "[Desktop Entry]\nType=Directory\nName=General Bots\nComment=General Bots applications\nIcon=general-bots\n",
    )
    .map_err(|error| format!("write menu directory: {error}"))?;
    track("menu-directory", &directory);

    let menu = menu_dir.join("general-bots.menu");
    fs::write(
        &menu,
        "<!DOCTYPE Menu PUBLIC \"-//freedesktop//DTD Menu 1.0//EN\" \"http://www.freedesktop.org/standards/menu-spec/menu-1.0.dtd\">\n<Menu>\n  <Name>Applications</Name>\n  <Menu>\n    <Name>General Bots</Name>\n    <Directory>general-bots.directory</Directory>\n    <Include>\n      <Category>GeneralBots</Category>\n    </Include>\n  </Menu>\n</Menu>\n",
    )
    .map_err(|error| format!("write menu group: {error}"))?;
    track("menu-group", &menu);

    if desktop_dir.is_dir() {
        let shortcut = desktop_dir.join("General Bots.desktop");
        fs::write(
            &shortcut,
            desktop_entry(
                "General Bots",
                "Open the General Bots launcher",
                &launcher_exec,
                &exe_dir,
                "general-bots",
                "Office;Network;GeneralBots;",
                "",
                "general-bots",
                "desktop-shortcut",
            ),
        )
        .map_err(|error| format!("write desktop shortcut: {error}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(metadata) = fs::metadata(&shortcut) {
                let mut permissions = metadata.permissions();
                permissions.set_mode(0o755);
                let _ = fs::set_permissions(&shortcut, permissions);
            }
        }
        track("desktop-shortcut", &shortcut);
    }

    drop(track);
    let tmp = manifest_dir.join(format!("artifacts.{}.tmp", std::process::id()));
    fs::write(&tmp, artifacts).map_err(|error| format!("write artifact manifest: {error}"))?;
    fs::rename(&tmp, &manifest_path).map_err(|error| format!("store artifact manifest: {error}"))?;

    for command in ["update-desktop-database", "gtk-update-icon-cache", "xdg-desktop-menu"] {
        let args: Vec<String> = match command {
            "update-desktop-database" => vec![app_dir.to_string_lossy().into_owned()],
            "gtk-update-icon-cache" => vec!["-q".into(), "-t".into(), icon_dir.to_string_lossy().into_owned()],
            _ => vec!["forceupdate".into()],
        };
        let run = || -> Result<(), crate::desktop::safe_command::SafeCommandError> {
            let mut cmd = crate::desktop::safe_command::SafeCommand::new(command)?;
            for arg in &args {
                cmd = cmd.arg(arg)?;
            }
            cmd.output()?;
            Ok(())
        };
        let _ = run();
    }
    Ok(current())
}

/// Called by the wizard handoff after the executable and icons exist.
pub fn register_installed() -> Result<DesktopRegistrationSummary, String> {
    let platform = std::env::consts::OS;
    if platform == "windows" || platform == "macos" {
        // Installer hooks/scripts own Windows and macOS shortcut creation;
        // report the current state instead of creating a second set.
        let info = current();
        if info.registered {
            return Ok(info);
        }
        return Err(info.manual_step);
    }
    register_linux()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exec_values_are_quoted_for_desktop_entry_rules() {
        assert_eq!(desktop_quote("/opt/General Bots/general-bots"), "\"/opt/General Bots/general-bots\"");
        assert_eq!(desktop_quote("/tmp/a$b\"c"), "\"/tmp/a\\$b\\\"c\"");
    }

    #[test]
    fn mime_types_only_include_available_formats_for_the_target_app() {
        let docs = mime_types_for("docs");
        assert!(docs.contains("application/vnd.openxmlformats-officedocument.wordprocessingml.document"));
        assert!(!docs.contains("application/pdf"), "unavailable pdf must not be advertised");
        let sheet = mime_types_for("sheet");
        assert!(sheet.contains("text/csv"));
        assert!(!sheet.contains("application/vnd.ms-excel.sheet.binary.macroEnabled.12"));
    }

    #[test]
    fn summary_describes_platform_group_and_shortcut() {
        let info = summary();
        assert_eq!(info.group_name, "General Bots");
        assert!(!info.platform.is_empty());
        assert!(!info.group_path.is_empty());
        assert!(!info.launcher_path.is_empty());
        assert!(!info.desktop_shortcut.is_empty());
        assert!(!info.manifest_path.is_empty());
    }
}
