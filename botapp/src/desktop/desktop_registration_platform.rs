//! Platform-specific paths for the desktop registration summary (#4179).

use std::path::{Path, PathBuf};

use super::DesktopRegistrationSummary;

pub(super) fn windows_summary(
    platform: &str,
    home: PathBuf,
    appdata: Option<PathBuf>,
    local_appdata: Option<PathBuf>,
) -> DesktopRegistrationSummary {
    let programs = appdata
        .unwrap_or_else(|| home.join("AppData").join("Roaming"))
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("General Bots");
    let desktop = home.join("Desktop").join("General Bots.lnk");
    let manifest = local_appdata
        .unwrap_or_else(|| home.join("AppData").join("Local"))
        .join("GeneralBots")
        .join("desktop-artifacts.tsv");
    DesktopRegistrationSummary {
        group_name: "General Bots".to_string(),
        group_path: programs.to_string_lossy().into_owned(),
        launcher_path: programs.join("General Bots.lnk").to_string_lossy().into_owned(),
        desktop_shortcut: desktop.to_string_lossy().into_owned(),
        manifest_path: manifest.to_string_lossy().into_owned(),
        platform: platform.to_string(),
        registered: false,
        icons_ready: false,
        manual_step: String::new(),
    }
}

pub(super) fn macos_summary(platform: &str, home: PathBuf) -> DesktopRegistrationSummary {
    let applications = if Path::new("/Applications")
        .metadata()
        .map(|m| m.permissions().readonly())
        .unwrap_or(true)
    {
        home.join("Applications")
    } else {
        PathBuf::from("/Applications")
    };
    let group = applications.join("General Bots");
    let desktop = home.join("Desktop").join("General Bots");
    let manifest = home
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
        platform: platform.to_string(),
        registered: false,
        icons_ready: false,
        manual_step: String::new(),
    }
}
