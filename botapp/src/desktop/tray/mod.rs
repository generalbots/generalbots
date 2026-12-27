use anyhow::Result;
#[cfg(any(target_os = "linux", target_os = "macos"))]
use botvideo::safe_command::SafeCommand;
use std::sync::Arc;
#[cfg(feature = "desktop-tray")]
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
#[cfg(feature = "desktop-tray")]
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::AppHandle;
use tokio::sync::RwLock;

mod menu;
mod service;

pub use menu::quit_requested;
pub(crate) use menu::quit;
pub use service::{ServiceMonitor, ServiceStatus};

#[derive(Clone)]
pub struct TrayManager {
    hostname: Arc<RwLock<Option<String>>>,
    running_mode: RunningMode,
    tray_active: Arc<RwLock<bool>>,
    #[cfg(feature = "desktop-tray")]
    tray_handle: Arc<std::sync::Mutex<Option<TrayIcon>>>,
}

impl std::fmt::Debug for TrayManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TrayManager")
            .field("hostname", &self.hostname)
            .field("running_mode", &self.running_mode)
            .field("tray_active", &self.tray_active)
            .finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunningMode {
    Server,
    Desktop,
    Client,
}

#[derive(Debug, Clone, Copy)]
pub enum TrayEvent {
    NewChat,
    Launcher,
    Files,
    Open,
    Settings,
    About,
    Quit,
}

impl TrayManager {
    #[must_use]
    pub fn new() -> Self {
        Self {
            hostname: Arc::new(RwLock::new(None)),
            running_mode: RunningMode::Desktop,
            tray_active: Arc::new(RwLock::new(false)),
            #[cfg(feature = "desktop-tray")]
            tray_handle: Arc::new(std::sync::Mutex::new(None)),
        }
    }

    #[must_use]
    pub fn with_mode(mode: RunningMode) -> Self {
        Self {
            hostname: Arc::new(RwLock::new(None)),
            running_mode: mode,
            tray_active: Arc::new(RwLock::new(false)),
            #[cfg(feature = "desktop-tray")]
            tray_handle: Arc::new(std::sync::Mutex::new(None)),
        }
    }

    pub async fn start(&self, app: &AppHandle) -> Result<()> {
        match self.running_mode {
            RunningMode::Desktop => {
                self.start_desktop_mode(app).await?;
            }
            RunningMode::Server => {
                log::info!("Running in server mode - tray icon disabled");
            }
            RunningMode::Client => {
                self.start_client_mode(app).await;
            }
        }
        Ok(())
    }

    pub async fn start_desktop_mode(&self, app: &AppHandle) -> Result<()> {
        log::info!("Starting desktop mode tray icon");
        let mut active = self.tray_active.write().await;
        *active = true;
        drop(active);

        self.setup_tray(app);
        Ok(())
    }

    fn setup_tray(&self, app: &AppHandle) {
        #[cfg(feature = "desktop-tray")]
        {
            log::info!(
                "Initializing unified system tray via tauri::tray for mode: {:?}",
                self.running_mode
            );

            let new_chat =
                match MenuItem::with_id(app, menu::NEW_CHAT_ID, crate::desktop::i18n::t("tray-new-chat"), true, None::<&str>) {
                    Ok(item) => item,
                    Err(e) => {
                        log::error!("Failed to create tray New Chat item: {e}");
                        return;
                    }
                };
            let files = match MenuItem::with_id(app, menu::FILES_ID, crate::desktop::i18n::t("tray-files"), true, None::<&str>) {
                Ok(item) => item,
                Err(e) => {
                    log::error!("Failed to create tray Files item: {e}");
                    return;
                }
            };
            let launcher = match MenuItem::with_id(app, menu::LAUNCHER_ID, crate::desktop::i18n::t("tray-launcher"), true, None::<&str>) {
                Ok(item) => item,
                Err(e) => {
                    log::error!("Failed to create tray Launcher item: {e}");
                    return;
                }
            };
            let search = match MenuItem::with_id(app, menu::SEARCH_ID, crate::desktop::i18n::t("tray-search"), true, None::<&str>) {
                Ok(item) => item,
                Err(e) => {
                    log::error!("Failed to create tray Search item: {e}");
                    return;
                }
            };
            let drive_sync =
                match MenuItem::with_id(app, menu::SYNC_ID, crate::desktop::i18n::t("tray-drive-sync"), true, None::<&str>) {
                    Ok(item) => item,
                    Err(e) => {
                        log::error!("Failed to create tray Drive Sync item: {e}");
                        return;
                    }
                };
            let settings =
                match MenuItem::with_id(app, menu::SETTINGS_ID, crate::desktop::i18n::t("tray-settings"), true, None::<&str>) {
                    Ok(item) => item,
                    Err(e) => {
                        log::error!("Failed to create tray Settings item: {e}");
                        return;
                    }
                };
            let about = match MenuItem::with_id(app, menu::ABOUT_ID, crate::desktop::i18n::t("tray-about"), true, None::<&str>) {
                Ok(item) => item,
                Err(e) => {
                    log::error!("Failed to create tray About item: {e}");
                    return;
                }
            };
            let quit = match MenuItem::with_id(app, menu::QUIT_ID, crate::desktop::i18n::t("tray-quit"), true, None::<&str>) {
                Ok(item) => item,
                Err(e) => {
                    log::error!("Failed to create tray Quit item: {e}");
                    return;
                }
            };
            let first_separator = match PredefinedMenuItem::separator(app) {
                Ok(item) => item,
                Err(e) => {
                    log::error!("Failed to create tray menu separator: {e}");
                    return;
                }
            };
            let second_separator = match PredefinedMenuItem::separator(app) {
                Ok(item) => item,
                Err(e) => {
                    log::error!("Failed to create tray menu separator: {e}");
                    return;
                }
            };

            let tray_menu = match Menu::with_items(
                app,
                &[
                    &launcher,
                    &search,
                    &new_chat,
                    &files,
                &drive_sync,
                    &first_separator,
                    &settings,
                    &about,
                    &second_separator,
                    &quit,
                ],
            ) {
                Ok(menu) => menu,
                Err(e) => {
                    log::error!("Failed to create tray menu: {e}");
                    return;
                }
            };

            // The official bundled General Bots icon. It is decoded at compile
            // time from the same PNG the installer uses, so the tray can never
            // drift into a generated placeholder again (#1826).
            let icon = tauri::include_image!("icons/icon.png");

            let tray_builder = TrayIconBuilder::with_id("main")
                .menu(&tray_menu)
                .tooltip(app.package_info().name.as_str())
                .icon(icon)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| {
                    if !menu::handle_menu_event(app, event.id().as_ref()) {
                        log::debug!("Unhandled tray menu event: {}", event.id().as_ref());
                    }
                })
                .on_tray_icon_event(|tray, event| {
                    let app = tray.app_handle();
                    match event {
                        TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        } => menu::handle_tray_click(app),
                        // #4179 — double-click and the prominent menu action
                        // both open the shared General Bots launcher. The
                        // suite's own omnibox search remains a separate tray
                        // action instead of owning the double-click gesture.
                        TrayIconEvent::DoubleClick {
                            button: MouseButton::Left,
                            ..
                        } => menu::handle_tray_double_click(app),
                        _ => {}
                    }
                });

            match tray_builder.build(app) {
                Ok(tray) => {
                    if let Ok(mut handle) = self.tray_handle.lock() {
                        *handle = Some(tray);
                        log::info!("Tray icon created successfully");
                    }
                }
                Err(e) => {
                    log::error!("Failed to build tray icon: {e}");
                }
            }
        }
    }

    async fn start_client_mode(&self, app: &AppHandle) {
        log::info!("Starting client mode with minimal tray");
        let mut active = self.tray_active.write().await;
        *active = true;
        drop(active);
        self.setup_tray(app);
    }

    #[must_use]
    pub fn get_mode_string(&self) -> String {
        match self.running_mode {
            RunningMode::Desktop => "Desktop".to_string(),
            RunningMode::Server => "Server".to_string(),
            RunningMode::Client => "Client".to_string(),
        }
    }

    pub async fn update_status(&self, status: &str) -> Result<()> {
        let active = self.tray_active.read().await;
        let is_active = *active;
        drop(active);

        if is_active {
            log::info!("Tray status: {status}");
        }
        Ok(())
    }

    pub async fn set_tooltip(&self, tooltip: &str) -> Result<()> {
        let active = self.tray_active.read().await;
        let is_active = *active;
        drop(active);

        if is_active {
            #[cfg(feature = "desktop-tray")]
            if let Ok(handle) = self.tray_handle.lock() {
                if let Some(tray) = handle.as_ref() {
                    if let Err(e) = tray.set_tooltip(Some(tooltip)) {
                        log::warn!("Failed to set tray tooltip: {e}");
                    }
                }
            }
            log::debug!("Tray tooltip: {tooltip}");
        }
        Ok(())
    }

    pub async fn show_notification(&self, title: &str, body: &str) -> Result<()> {
        let active = self.tray_active.read().await;
        let is_active = *active;
        drop(active);

        if is_active {
            log::info!("Notification: {title} - {body}");

            #[cfg(target_os = "linux")]
            {
                // #2502 — the webview tree runs on an isolated session bus.
                // Notifications are shell-owned, so they opt back into the
                // original bus explicitly instead of inheriting it.
                let mut command = SafeCommand::new("notify-send")
                    .and_then(|c| c.arg(title))
                    .and_then(|c| c.arg(body));
                if let Some(bus) = crate::desktop::dbus_isolation::shell_bus_address() {
                    command = command.and_then(|c| c.env("DBUS_SESSION_BUS_ADDRESS", bus));
                }
                if let Ok(cmd) = command {
                    let _ = cmd.execute();
                }
            }

            #[cfg(target_os = "macos")]
            {
                let script = format!("display notification \"{body}\" with title \"{title}\"");
                if let Ok(cmd) = SafeCommand::new("osascript")
                    .and_then(|c| c.arg("-e"))
                    .and_then(|c| c.arg(&script))
                {
                    let _ = cmd.execute();
                }
            }
        }
        Ok(())
    }

    pub async fn get_hostname(&self) -> Option<String> {
        let hostname = self.hostname.read().await;
        hostname.clone()
    }

    pub async fn set_hostname(&self, new_hostname: String) {
        let mut hostname = self.hostname.write().await;
        *hostname = Some(new_hostname);
    }

    pub async fn stop(&self) {
        let mut active = self.tray_active.write().await;
        *active = false;
        drop(active);
        log::info!("Tray manager stopped");
    }

    pub async fn is_active(&self) -> bool {
        let active = self.tray_active.read().await;
        let result = *active;
        drop(active);
        result
    }

    /// Synchronous check used by the exit handler to keep the host reachable
    /// in tray mode after the final window closes.
    #[must_use]
    pub fn active_now(&self) -> bool {
        self.tray_active
            .try_read()
            .map(|active| *active)
            .unwrap_or(false)
    }

    pub fn handle_event(&self, app: &AppHandle, event: TrayEvent) {
        let mode = self.get_mode_string();
        match event {
            TrayEvent::NewChat => {
                log::info!("Tray event: New Chat (mode: {mode})");
                menu::new_chat(app);
            }
            TrayEvent::Launcher => {
                log::info!("Tray event: Open launcher (mode: {mode})");
                menu::open_launcher(app);
            }
            TrayEvent::Files => {
                log::info!("Tray event: Files (mode: {mode})");
                menu::open_app(app, "drive", false);
            }
            TrayEvent::Open => {
                log::info!("Tray event: Open main window (mode: {mode})");
                menu::show_main_window(app);
            }
            TrayEvent::Settings => {
                log::info!("Tray event: Open settings (mode: {mode})");
                menu::open_app(app, "settings", false);
            }
            TrayEvent::About => {
                log::info!("Tray event: Show about dialog (mode: {mode})");
                menu::open_app(app, "about", false);
            }
            TrayEvent::Quit => {
                log::info!("Tray event: Quit application (mode: {mode})");
                // #4179 — route through the shared coordinator so open windows
                // can prompt about unsaved work before the host exits.
                let _ = crate::desktop::quit::request_quit(app);
            }
        }
    }
}

impl Default for TrayManager {
    fn default() -> Self {
        Self::new()
    }
}
