//! One running copy per person. A second launch exits at once, forwards its
//! typed request (`--launcher`, `--app <id>`, `--open <path>`) to the running
//! host and brings the right window to the front: two copies would start two
//! servers on the same data stack and ports.

use log::{info, warn};
use std::path::Path;
use tauri::{AppHandle, Builder, Emitter, Manager, Runtime, WebviewWindow};

use super::requests::{is_quit_request, parse_launch_args, DesktopLaunchQueue, DesktopRequest};
use super::window_bounds::app_window_label;
use super::windows::{LAUNCHER_WINDOW_LABEL, SETTINGS_WINDOW_LABEL};

/// Whether this process takes part in the guard. The splash preview and the
/// hidden test rig (its own WebView profile and server) run beside the
/// person's own copy, so they skip it.
fn enabled() -> bool {
    !super::splash::is_test_rig() && super::splash::splash_preview_seconds().is_none()
}

/// Native window labels a forwarded request should focus, in request order.
/// Launcher requests target the reusable launcher; app/file requests target
/// the app's own window when it already exists.
pub(super) fn requested_window_labels(requests: &[DesktopRequest]) -> Vec<String> {
    let mut labels = Vec::new();
    for request in requests {
        let label = match request {
            DesktopRequest::Launcher => Some(LAUNCHER_WINDOW_LABEL.to_string()),
            DesktopRequest::App { app_id, .. } | DesktopRequest::Open { app_id, .. } => {
                app_window_label(app_id).ok()
            }
        };
        if let Some(label) = label {
            if !labels.contains(&label) {
                labels.push(label);
            }
        }
    }
    labels
}

/// Adds the guard to the builder. It must be the first plugin registered, so
/// a second copy exits before anything else starts.
pub fn register<R: Runtime>(builder: Builder<R>) -> Builder<R> {
    if !enabled() {
        info!("single-instance guard skipped (test rig or splash preview)");
        return builder;
    }
    builder.plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
        if is_quit_request(&args) {
            info!("pre-removal quit request forwarded to the running host");
            let _ = super::quit::request_quit(app);
            return;
        }
        // Parse both first and subsequent launches through the same queue.
        match parse_launch_args(&args, Path::new(&cwd)) {
            Ok(requests) => {
                let count = requests.len();
                let labels = requested_window_labels(&requests);
                if let Some(queue) = app.try_state::<DesktopLaunchQueue>() {
                    queue.push_all(requests);
                }
                if count > 0 {
                    // Wake the already-loaded shell; the queue stays intact
                    // until it drains, so a request sent during boot is not
                    // lost or delivered twice.
                    let _ = app.emit("gb-desktop-request-ready", ());
                }
                info!("second launch: forwarded {count} desktop request(s)");
                if !focus_labels(app, &labels) {
                    focus_running_window(app);
                }
            }
            Err(error) => {
                warn!("second launch: ignoring invalid request: {error}");
                focus_running_window(app);
            }
        }
    }))
}

fn focus_labels<R: Runtime>(app: &AppHandle<R>, labels: &[String]) -> bool {
    for label in labels {
        if let Some(window) = app.get_webview_window(label) {
            bring_forward(&window);
            return true;
        }
    }
    false
}

fn bring_forward<R: Runtime>(window: &WebviewWindow<R>) {
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
}

/// The wizard owns the first run; while the server boots the splash is the
/// window the person is waiting on; afterwards the suite, even when it was
/// hidden in the tray or minimised.
fn focus_running_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(wizard) = app.get_webview_window("wizard") {
        bring_forward(&wizard);
        return;
    }
    if let Some(splash) = app.get_webview_window("splash") {
        if splash.is_visible().unwrap_or(false) {
            bring_forward(&splash);
            return;
        }
    }
    if let Some(main) = app.get_webview_window("main") {
        bring_forward(&main);
        return;
    }
    if let Some(launcher) = app.get_webview_window(LAUNCHER_WINDOW_LABEL) {
        bring_forward(&launcher);
        return;
    }
    if let Some(settings) = app.get_webview_window(SETTINGS_WINDOW_LABEL) {
        bring_forward(&settings);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forwarded_requests_focus_their_own_window_in_order() {
        let requests = vec![
            DesktopRequest::Open {
                path: "/tmp/a.xlsx".to_string(),
                app_id: "sheet".to_string(),
                desktop_id: "org.generalbots.desktop.app.sheet.desktop".to_string(),
            },
            DesktopRequest::Launcher,
            DesktopRequest::App {
                app_id: "docs".to_string(),
                params: None,
            },
            DesktopRequest::App {
                app_id: "sheet".to_string(),
                params: None,
            },
        ];
        assert_eq!(
            requested_window_labels(&requests),
            vec!["gb-app-sheet", "gb-launcher", "gb-app-docs"]
        );
    }

    #[test]
    fn invalid_request_ids_never_produce_window_labels() {
        let requests = vec![DesktopRequest::App {
            app_id: "../../evil".to_string(),
            params: None,
        }];
        assert!(requested_window_labels(&requests).is_empty());
    }
}
