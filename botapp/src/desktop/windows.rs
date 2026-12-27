//! Native top-level windows for Desktop Edition apps and the launcher (#4179).
//!
//! One shared host process owns the backend stack, session and tray. Each
//! eligible app gets its own top-level window (`gb-app-<id>`) that mounts only
//! the app view; the launcher (`gb-launcher`) and Settings (`gb-settings`) are
//! also single reusable windows. Re-activating an app focuses its existing
//! window; a file request is queued in [`WindowInbox`] and delivered exactly
//! once when the window's shell is ready.

use log::{info, warn};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder,
};

use super::requests::canonical_app_id_reference;
use super::local_files::ApprovedLocalFiles;
use super::window_bounds::{
    app_window_label, clamp_bounds, is_owned_window_label, load_bounds, save_bounds_entry,
    MonitorRect, WindowBounds,
};

const APP_DEFAULT_WIDTH: u32 = 1200;
const APP_DEFAULT_HEIGHT: u32 = 800;
const LAUNCHER_WIDTH: u32 = 920;
const LAUNCHER_HEIGHT: u32 = 640;
const SETTINGS_WIDTH: u32 = 1040;
const SETTINGS_HEIGHT: u32 = 760;
const MIN_WIDTH: f64 = 640.0;
const MIN_HEIGHT: f64 = 480.0;
pub const LAUNCHER_WINDOW_LABEL: &str = "gb-launcher";
pub const SETTINGS_WINDOW_LABEL: &str = "gb-settings";

/// Requests waiting for a particular native window to finish booting. The
/// shell drains them through `desktop_take_window_requests` once it is ready,
/// so a request emitted while the page is still loading is never lost.
#[derive(Default)]
pub struct WindowInbox {
    pending: Mutex<HashMap<String, Vec<serde_json::Value>>>,
}

impl WindowInbox {
    pub fn push(&self, window_label: &str, request: serde_json::Value) {
        let Ok(mut map) = self.pending.lock() else {
            return;
        };
        map.entry(window_label.to_string()).or_default().push(request);
    }

    pub fn take(&self, window_label: &str) -> Vec<serde_json::Value> {
        let Ok(mut map) = self.pending.lock() else {
            return Vec::new();
        };
        map.remove(window_label).unwrap_or_default()
    }
}

#[tauri::command]
pub fn desktop_take_window_requests(
    window: tauri::Window,
    inbox: State<'_, WindowInbox>,
) -> Vec<serde_json::Value> {
    inbox.take(window.label())
}

fn bounds_file(app: &AppHandle) -> PathBuf {
    match app.path().app_config_dir() {
        Ok(dir) => dir.join("window-bounds.json"),
        Err(_) => PathBuf::from(".general-bots").join("window-bounds.json"),
    }
}

fn stored_bounds(app: &AppHandle, label: &str) -> Option<WindowBounds> {
    let raw = fs::read_to_string(bounds_file(app)).ok()?;
    load_bounds(&raw).get(label).copied()
}

/// Persist the physical bounds of a native app/launcher/settings window. Called
/// from the global close handler before the window goes away; failures only
/// log because closing the view must still succeed.
pub fn remember_window_bounds(window: &WebviewWindow) {
    let label = window.label();
    if !is_owned_window_label(label) {
        return;
    }
    let (Ok(position), Ok(size)) = (window.outer_position(), window.outer_size()) else {
        return;
    };
    let app = window.app_handle();
    let path = bounds_file(app);
    let raw = fs::read_to_string(&path).unwrap_or_default();
    let bounds = WindowBounds {
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
    };
    match save_bounds_entry(&raw, label, bounds) {
        Ok(updated) => {
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Err(error) = fs::write(&path, updated) {
                warn!("could not save window bounds for {label}: {error}");
            }
        }
        Err(error) => warn!("could not serialize window bounds for {label}: {error}"),
    }
}

fn monitor_rects(app: &AppHandle) -> Vec<MonitorRect> {
    let monitors = if let Some(anchor) = app.get_webview_window("main") {
        match anchor.available_monitors() {
            Ok(monitors) => monitors,
            Err(_) => return Vec::new(),
        }
    } else {
        match app.primary_monitor() {
            Ok(Some(monitor)) => vec![monitor],
            _ => return Vec::new(),
        }
    };
    monitors
        .iter()
        .map(|monitor| {
            let position = monitor.position();
            let size = monitor.size();
            MonitorRect {
                x: position.x,
                y: position.y,
                width: size.width,
                height: size.height,
            }
        })
        .collect()
}

fn suite_url(query: &str) -> WebviewUrl {
    let port = crate::desktop::sidecar_port();
    match tauri::Url::parse(&format!(
        "http://127.0.0.1:{port}/suite/desktop.html?{query}"
    )) {
        Ok(url) => WebviewUrl::External(url),
        Err(error) => {
            warn!("could not build the suite URL for a native window: {error}");
            WebviewUrl::App(format!("suite/desktop.html?{query}").into())
        }
    }
}

fn bring_forward(window: &WebviewWindow) {
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
}

fn create_window(
    app: &AppHandle,
    label: &str,
    title: &str,
    query: &str,
    default_size: (u32, u32),
) -> Result<WebviewWindow, String> {
    let saved = stored_bounds(app, label);
    let bounds = clamp_bounds(saved, &monitor_rects(app), default_size);
    let mut builder = WebviewWindowBuilder::new(app, label, suite_url(query))
        .title(title)
        .inner_size(f64::from(bounds.width), f64::from(bounds.height))
        .min_inner_size(MIN_WIDTH, MIN_HEIGHT)
        .resizable(true)
        .visible(true);
    if saved.is_none() {
        builder = builder.center();
    }
    let window = builder
        .build()
        .map_err(|error| format!("could not open the {label} window: {error}"))?;
    if let Err(error) = super::app_user_model::apply_to_window(&window, label) {
        warn!("could not assign the native identity for {label}: {error}");
    }
    if saved.is_some() {
        if let Err(error) = window.set_position(PhysicalPosition::new(bounds.x, bounds.y)) {
            warn!("could not restore the position of {label}: {error}");
        }
        if let Err(error) =
            window.set_size(PhysicalSize::new(bounds.width, bounds.height))
        {
            warn!("could not restore the size of {label}: {error}");
        }
    }
    Ok(window)
}

fn file_request(app_id: &str, path: &str) -> Result<serde_json::Value, String> {
    let format = super::associations::format_for_path(std::path::Path::new(path))
        .ok_or_else(|| "Unsupported file type".to_string())?;
    if !format.available {
        return Err(format
            .reason
            .unwrap_or("This file type is not available yet")
            .to_string());
    }
    if format.target != app_id {
        return Err("This file belongs to a different app".to_string());
    }
    Ok(serde_json::json!({
        "kind": "open",
        "path": path,
        "appId": app_id,
        "desktopId": super::associations::target_desktop_id(app_id),
    }))
}

/// Open (or focus) the native window for a catalog app. A file request is
/// queued for the window instead of being interpolated into a URL or script.
pub fn open_app_window(
    app: &AppHandle,
    app_id: &str,
    file_path: Option<&str>,
) -> Result<(), String> {
    let canonical = canonical_app_id_reference(app_id)
        .ok_or_else(|| format!("Unknown desktop app id: {app_id}"))?;
    let label = app_window_label(canonical)?;
    let request = match file_path {
        Some(path) => {
            let request = file_request(canonical, path)?;
            if let Some(approved) = app.try_state::<ApprovedLocalFiles>() {
                approved.approve(std::path::Path::new(path));
            }
            Some(request)
        }
        None => None,
    };
    if let Some(window) = app.get_webview_window(&label) {
        bring_forward(&window);
        if let Some(request) = request {
            if let Some(inbox) = app.try_state::<WindowInbox>() {
                inbox.push(&label, request);
            }
            let _ = window.emit("gb-desktop-request-ready", ());
        }
        return Ok(());
    }
    let title = app_title(canonical);
    let query = format!("ui=app&app={canonical}");
    let window = create_window(
        app,
        &label,
        &title,
        &query,
        (APP_DEFAULT_WIDTH, APP_DEFAULT_HEIGHT),
    )?;
    if let Some(request) = request {
        if let Some(inbox) = app.try_state::<WindowInbox>() {
            inbox.push(&label, request);
        }
        let _ = window.emit("gb-desktop-request-ready", ());
    }
    info!("opened native app window {label}");
    Ok(())
}

fn app_title(app_id: &str) -> String {
    let key = format!("app-{app_id}-name");
    let localized = crate::desktop::i18n::t(&key);
    if !localized.is_empty() && localized != key {
        return localized;
    }
    match app_id {
        "docs" => "Docs",
        "sheet" => "Sheets",
        "slides" => "Slides",
        "photos" => "Photos",
        "chat" => "Chat",
        "drive" => "Explorer",
        "mail" => "Mail",
        "tasks" => "Tasks",
        "calendar" => "Calendar",
        "notes" => "Sticky Notes",
        "files" => "Files",
        _ => app_id,
    }
    .to_string()
}

/// Open or focus the single reusable General Bots launcher window.
pub fn open_launcher_window(app: &AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(LAUNCHER_WINDOW_LABEL) {
        bring_forward(&window);
        let _ = window.emit("gb-launcher-focus-search", ());
        return Ok(());
    }
    let title = crate::desktop::i18n::t("launcher-title");
    let title = if title.is_empty() || title == "launcher-title" {
        "General Bots".to_string()
    } else {
        title
    };
    create_window(
        app,
        LAUNCHER_WINDOW_LABEL,
        &title,
        "ui=launcher",
        (LAUNCHER_WIDTH, LAUNCHER_HEIGHT),
    )?;
    info!("opened the native launcher window");
    Ok(())
}

/// Open or focus the shared Settings window directly on File associations.
pub fn open_settings_window(app: &AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(SETTINGS_WINDOW_LABEL) {
        bring_forward(&window);
        let _ = window.emit("gb-settings-open-section", "file-associations");
        return Ok(());
    }
    let title = crate::desktop::i18n::t("file-assoc-title");
    let title = if title.is_empty() || title == "file-assoc-title" {
        "Settings".to_string()
    } else {
        title
    };
    create_window(
        app,
        SETTINGS_WINDOW_LABEL,
        &title,
        "ui=app&app=settings&section=file-associations",
        (SETTINGS_WIDTH, SETTINGS_HEIGHT),
    )?;
    info!("opened the shared settings window");
    Ok(())
}

pub fn focus_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        bring_forward(&window);
    }
}

/// Signing out clears protected content in every native window, not only the
/// one where the user pressed Sign out.
pub fn broadcast_session_cleared(app: &AppHandle) -> usize {
    let windows = app.webview_windows();
    let mut count = 0usize;
    for window in windows.values() {
        if let Err(error) = window.emit("gb:desktop:session-cleared", ()) {
            warn!("could not notify window {} about sign-out: {error}", window.label());
            continue;
        }
        count += 1;
    }
    count
}

#[tauri::command]
pub fn desktop_open_app_window(
    app: tauri::AppHandle,
    app_id: String,
    file_path: Option<String>,
) -> Result<(), String> {
    open_app_window(&app, &app_id, file_path.as_deref())
}

#[tauri::command]
pub fn desktop_open_launcher_window(app: tauri::AppHandle) -> Result<(), String> {
    open_launcher_window(&app)
}

#[tauri::command]
pub fn desktop_open_settings_window(app: tauri::AppHandle) -> Result<(), String> {
    open_settings_window(&app)
}

#[tauri::command]
pub fn desktop_focus_main_window(app: tauri::AppHandle) -> Result<(), String> {
    focus_main_window(&app);
    Ok(())
}

#[tauri::command]
pub fn desktop_broadcast_session_cleared(app: tauri::AppHandle) -> usize {
    broadcast_session_cleared(&app)
}

#[tauri::command]
pub fn desktop_is_native_window_host() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inbox_delivers_a_window_request_once() {
        let inbox = WindowInbox::default();
        inbox.push("gb-app-docs", serde_json::json!({ "kind": "open", "path": "/tmp/a.docx" }));
        inbox.push("gb-app-sheet", serde_json::json!({ "kind": "app" }));
        let first = inbox.take("gb-app-docs");
        assert_eq!(first.len(), 1);
        assert_eq!(first[0]["kind"], "open");
        assert!(inbox.take("gb-app-docs").is_empty());
        assert_eq!(inbox.take("gb-app-sheet").len(), 1);
    }

    #[test]
    fn file_request_requires_matching_available_format() {
        let request = file_request("sheet", "/tmp/report.xlsx").expect("valid sheet request");
        assert_eq!(request["appId"], "sheet");
        assert_eq!(request["desktopId"], "org.generalbots.desktop.app.sheet.desktop");
        assert!(file_request("docs", "/tmp/report.xlsx").is_err());
        assert!(file_request("docs", "/tmp/archive.pdf").is_err());
        assert!(file_request("docs", "/tmp/setup.exe").is_err());
    }
}
