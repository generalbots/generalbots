//! Shared desktop launch requests (#4179).
//!
//! Every launch path (desktop shortcut, per-app launcher, file association)
//! enters the same single-instance host. The command line is parsed into typed
//! requests, validated against the shared desktop catalog and queued until the
//! suite shell is ready, so a request is delivered exactly once even while the
//! wizard, server or sign-in screen is still starting.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use super::associations::{format_for_path, target_desktop_id};

/// Eligible desktop app ids, mirroring `WM.desktopEntries()` in
/// `01_registry.js` / `01c_desktop_catalog.js`. The botcheck desktop test keeps
/// this list in sync with the registry policy.
pub const KNOWN_DESKTOP_APP_IDS: &[&str] = &[
    "analytics", "approvals", "attendant", "automations", "banking", "billing", "browser",
    "calculator", "calendar", "campaigns", "canvas", "chat", "clock", "database", "desktop",
    "designer", "docs", "drive", "editor", "fraud", "goals", "handoff", "hr", "integrations",
    "jukebox", "kyc", "learn", "lists", "mail", "meet", "memory", "migration", "monitoring",
    "notes", "notepad", "o365", "paper", "people", "photos", "plan", "player", "pos",
    "products", "project", "recycle", "retail", "sheet", "slides", "social", "store", "tasks",
    "tax", "terminal", "tickets", "timeclock", "timer", "translation", "vault", "vibe",
    "video", "vision", "weather", "workspace", "xrm",
];

pub fn canonical_app_id_reference(id: &str) -> Option<&'static str> {
    let trimmed = id.trim();
    if trimmed.is_empty() {
        return None;
    }
    KNOWN_DESKTOP_APP_IDS
        .iter()
        .copied()
        .find(|candidate| *candidate == trimmed)
}

pub fn is_known_desktop_app_id(id: &str) -> bool {
    canonical_app_id_reference(id).is_some()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DesktopRequest {
    Launcher,
    App {
        #[serde(rename = "appId")]
        app_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        params: Option<serde_json::Value>,
    },
    Open {
        path: String,
        #[serde(rename = "appId")]
        app_id: String,
        #[serde(rename = "desktopId")]
        desktop_id: String,
    },
}

impl DesktopRequest {
    pub fn kind(&self) -> &'static str {
        match self {
            DesktopRequest::Launcher => "launcher",
            DesktopRequest::App { .. } => "app",
            DesktopRequest::Open { .. } => "open",
        }
    }
}

fn looks_like_executable(argv0: &str) -> bool {
    let lower = argv0.to_ascii_lowercase();
    argv0.contains('/')
        || argv0.contains('\\')
        || lower.ends_with(".exe")
        || lower.ends_with("generalbots")
        || lower.ends_with("general-bots")
        || lower.ends_with("botapp")
}

/// Parse `--launcher`, `--app <id>` and `--open <path>` into typed requests.
/// `cwd` is the forwarding process's working directory; relative file paths
/// are resolved against it. Unknown flags, unknown apps and unsupported or
/// URL-like inputs are rejected before anything reaches the UI.
pub fn parse_launch_args(args: &[String], cwd: &Path) -> Result<Vec<DesktopRequest>, String> {
    let mut requests = Vec::new();
    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if index == 0 && !arg.starts_with("--") && looks_like_executable(arg) {
            index += 1;
            continue;
        }
        match arg.as_str() {
            "--launcher" => {
                requests.push(DesktopRequest::Launcher);
                index += 1;
            }
            "--app" => {
                let value = args
                    .get(index + 1)
                    .ok_or_else(|| "--app needs an app id".to_string())?;
                let canonical = canonical_app_id_reference(value)
                    .ok_or_else(|| format!("Unknown desktop app id: {value}"))?;
                requests.push(DesktopRequest::App {
                    app_id: canonical.to_string(),
                    params: None,
                });
                index += 2;
            }
            "--open" => {
                let value = args
                    .get(index + 1)
                    .ok_or_else(|| "--open needs a local file path".to_string())?;
                if value.trim().is_empty() {
                    return Err("--open needs a local file path".to_string());
                }
                if value.contains('\0') {
                    return Err("--open path is not valid".to_string());
                }
                if value.contains("://") {
                    return Err("--open only accepts local files, not URLs".to_string());
                }
                let raw = Path::new(value);
                let resolved: PathBuf = if raw.is_absolute() {
                    raw.to_path_buf()
                } else {
                    cwd.join(raw)
                };
                if !resolved.is_absolute() {
                    return Err("could not resolve --open path".to_string());
                }
                let format = format_for_path(&resolved)
                    .ok_or_else(|| "Unsupported file type".to_string())?;
                if !format.available {
                    return Err(format
                        .reason
                        .unwrap_or("This file type is not available yet")
                        .to_string());
                }
                requests.push(DesktopRequest::Open {
                    path: resolved.to_string_lossy().into_owned(),
                    app_id: format.target.to_string(),
                    desktop_id: target_desktop_id(format.target),
                });
                index += 2;
            }
            other => {
                return Err(format!("Unsupported launch argument: {other}"));
            }
        }
    }
    Ok(requests)
}

#[derive(Debug, Clone)]
pub struct QueuedRequest {
    pub id: u64,
    pub request: DesktopRequest,
}

impl QueuedRequest {
    pub fn to_json(&self) -> serde_json::Value {
        let mut value = serde_json::to_value(&self.request).unwrap_or(serde_json::Value::Null);
        if let Some(object) = value.as_object_mut() {
            object.insert("id".to_string(), serde_json::Value::from(self.id));
        }
        value
    }
}

#[derive(Debug, Default)]
pub struct DesktopLaunchQueue {
    inner: Arc<Mutex<QueueState>>,
}

#[derive(Debug, Default)]
struct QueueState {
    next_id: u64,
    pending: VecDeque<QueuedRequest>,
}

impl DesktopLaunchQueue {
    pub fn from_requests(requests: Vec<DesktopRequest>) -> Self {
        let queue = Self::default();
        queue.push_all(requests);
        queue
    }

    /// First-launch requests from the process arguments. Invalid arguments are
    /// ignored (logged at the caller) so a typo can never stop the app booting.
    pub fn from_env() -> Self {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        match parse_launch_args(&args, &cwd) {
            Ok(requests) => Self::from_requests(requests),
            Err(error) => {
                if args.iter().any(|arg| arg.starts_with("--app") || arg == "--open" || arg == "--launcher") {
                    log::warn!("desktop launch arguments ignored: {error}");
                }
                Self::default()
            }
        }
    }

    pub fn push_all(&self, requests: Vec<DesktopRequest>) {
        if requests.is_empty() {
            return;
        }
        let Ok(mut state) = self.inner.lock() else {
            return;
        };
        for request in requests {
            state.next_id = state.next_id.saturating_add(1);
            let id = state.next_id;
            state.pending.push_back(QueuedRequest { id, request });
        }
    }

    pub fn push_args(&self, args: &[String], cwd: &Path) -> Result<usize, String> {
        let requests = parse_launch_args(args, cwd)?;
        let count = requests.len();
        self.push_all(requests);
        Ok(count)
    }

    /// Remove and return every pending request. A request can only be taken
    /// once; the UI drains on boot and on each ready notification.
    pub fn take(&self) -> Vec<QueuedRequest> {
        let Ok(mut state) = self.inner.lock() else {
            return Vec::new();
        };
        state.pending.drain(..).collect()
    }

    pub fn take_json(&self) -> Vec<serde_json::Value> {
        self.take().iter().map(QueuedRequest::to_json).collect()
    }

    pub fn len(&self) -> usize {
        self.inner.lock().map(|state| state.pending.len()).unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[tauri::command]
pub fn desktop_take_requests(queue: tauri::State<'_, DesktopLaunchQueue>) -> Vec<serde_json::Value> {
    queue.take_json()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn parses_launcher_and_app_flags_and_aliases() {
        let requests = parse_launch_args(&strings(&["--launcher"]), Path::new("/tmp")).unwrap();
        assert_eq!(requests, vec![DesktopRequest::Launcher]);
        let requests = parse_launch_args(&strings(&["--app", "sheet"]), Path::new("/tmp")).unwrap();
        assert_eq!(
            requests,
            vec![DesktopRequest::App {
                app_id: "sheet".to_string(),
                params: None,
            }]
        );
        let requests = parse_launch_args(&strings(&["--app", "crm"]), Path::new("/tmp")).unwrap();
        assert_eq!(
            requests,
            vec![DesktopRequest::App {
                app_id: "xrm".to_string(),
                params: None,
            }]
        );
    }

    #[test]
    fn resolves_relative_open_paths_against_senders_cwd() {
        let requests = parse_launch_args(
            &strings(&["--open", "reports/Q3 budget.xlsx"]),
            Path::new("/home/ana/work"),
        )
        .unwrap();
        let DesktopRequest::Open { path, app_id, desktop_id } = &requests[0] else {
            panic!("expected open request");
        };
        assert_eq!(path, "/home/ana/work/reports/Q3 budget.xlsx");
        assert_eq!(app_id, "sheet");
        assert_eq!(desktop_id, "org.generalbots.desktop.app.sheet.desktop");
    }

    #[test]
    fn preserves_absolute_paths_with_spaces_and_unicode() {
        let requests = parse_launch_args(
            &strings(&["--open", "/home/ana/Reuniões/plano 2026.docx"]),
            Path::new("/tmp"),
        )
        .unwrap();
        let DesktopRequest::Open { path, app_id, .. } = &requests[0] else {
            panic!("expected open request");
        };
        assert_eq!(path, "/home/ana/Reuniões/plano 2026.docx");
        assert_eq!(app_id, "docs");
    }

    #[test]
    fn supports_multiple_open_requests_and_keeps_order() {
        let requests = parse_launch_args(
            &strings(&["--open", "a.csv", "--open", "b.png", "--launcher"]),
            Path::new("/tmp"),
        )
        .unwrap();
        assert_eq!(requests.len(), 3);
        assert_eq!(requests[0].kind(), "open");
        assert_eq!(requests[1].kind(), "open");
        assert_eq!(requests[2], DesktopRequest::Launcher);
    }

    #[test]
    fn rejects_unknown_apps_urls_unsupported_formats_and_unknown_flags() {
        assert!(parse_launch_args(&strings(&["--app", "not-an-app"]), Path::new("/tmp")).is_err());
        assert!(parse_launch_args(&strings(&["--app", "preview"]), Path::new("/tmp")).is_err());
        assert!(parse_launch_args(&strings(&["--app", "settings"]), Path::new("/tmp")).is_err());
        assert!(parse_launch_args(
            &strings(&["--open", "https://example.org/file.docx"]),
            Path::new("/tmp")
        )
        .is_err());
        assert!(parse_launch_args(&strings(&["--open", "setup.exe"]), Path::new("/tmp")).is_err());
        assert!(parse_launch_args(&strings(&["--open", "report.pdf"]), Path::new("/tmp")).is_err());
        assert!(parse_launch_args(&strings(&["--shell", "rm"]), Path::new("/tmp")).is_err());
        assert!(parse_launch_args(&strings(&["--app"]), Path::new("/tmp")).is_err());
        assert!(parse_launch_args(&strings(&["--open"]), Path::new("/tmp")).is_err());
    }

    #[test]
    fn ignores_a_leading_executable_argument() {
        let requests = parse_launch_args(
            &strings(&["/opt/general-bots/generalbots", "--app", "docs"]),
            Path::new("/tmp"),
        )
        .unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].kind(), "app");
    }

    #[test]
    fn queue_delivers_each_request_exactly_once() {
        let queue = DesktopLaunchQueue::default();
        queue
            .push_args(&strings(&["--app", "sheet"]), Path::new("/tmp"))
            .unwrap();
        queue
            .push_args(&strings(&["--open", "/tmp/a.xlsx"]), Path::new("/tmp"))
            .unwrap();
        assert_eq!(queue.len(), 2);
        let first = queue.take_json();
        assert_eq!(first.len(), 2);
        assert_eq!(first[0]["kind"], "app");
        assert_eq!(first[0]["appId"], "sheet");
        assert!(first[0]["id"].as_u64().is_some());
        assert_eq!(first[1]["kind"], "open");
        assert_eq!(first[1]["path"], "/tmp/a.xlsx");
        assert_eq!(first[1]["appId"], "sheet");
        assert!(queue.take_json().is_empty(), "requests must not be delivered twice");
    }

    #[test]
    fn failed_parse_does_not_enqueue_partial_requests() {
        let queue = DesktopLaunchQueue::default();
        let result = queue.push_args(
            &strings(&["--app", "sheet", "--open", "unsupported.exe"]),
            Path::new("/tmp"),
        );
        assert!(result.is_err());
        assert!(queue.is_empty());
    }

    #[test]
    fn known_ids_match_desktop_policy_and_have_no_duplicates() {
        let mut seen = std::collections::BTreeSet::new();
        for id in KNOWN_DESKTOP_APP_IDS {
            assert!(seen.insert(*id), "duplicate known app id {id}");
            assert!(!["settings", "about", "preview", "minutes", "events", "plugins"]
                .contains(id));
        }
        assert!(is_known_desktop_app_id("photos"));
        assert!(is_known_desktop_app_id("sheet"));
        assert!(is_known_desktop_app_id("docs"));
        assert!(is_known_desktop_app_id("slides"));
    }
}
