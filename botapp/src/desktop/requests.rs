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

/// Exact `--desktop-request-quit` switch passed by package removal hooks
/// (`desktop/linux/prerm.sh`). A running host answers it through the shared
/// coordinated-quit flow so unsaved work is still prompted before exit.
pub fn is_quit_request(args: &[String]) -> bool {
    args.len() == 2 && args[1] == "--desktop-request-quit"
}

fn open_request(value: &str, cwd: &Path) -> Result<DesktopRequest, String> {
    if value.trim().is_empty() {
        return Err("file open needs a local file path".to_string());
    }
    if value.contains('\0') {
        return Err("file path is not valid".to_string());
    }
    if value.contains("://") {
        return Err("file open only accepts local files, not URLs".to_string());
    }
    let raw = Path::new(value);
    let resolved: PathBuf = if raw.is_absolute() {
        raw.to_path_buf()
    } else {
        cwd.join(raw)
    };
    if !resolved.is_absolute() {
        return Err("could not resolve file path".to_string());
    }
    let format = format_for_path(&resolved)
        .ok_or_else(|| "Unsupported file type".to_string())?;
    if !format.available {
        return Err(format
            .reason
            .unwrap_or("This file type is not available yet")
            .to_string());
    }
    Ok(DesktopRequest::Open {
        path: resolved.to_string_lossy().into_owned(),
        app_id: format.target.to_string(),
        desktop_id: target_desktop_id(format.target),
    })
}

/// Parse `--launcher`, `--app <id>` and `--open <path>` into typed requests.
/// `cwd` is the forwarding process's working directory; relative file paths
/// are resolved against it. Unknown flags, unknown apps and unsupported or
/// URL-like inputs are rejected before anything reaches the UI. Bare
/// positional local paths are accepted as file-open requests because desktop
/// entries use `%f` and file managers pass the selected file directly.
pub fn parse_launch_args(args: &[String], cwd: &Path) -> Result<Vec<DesktopRequest>, String> {
    let mut requests = Vec::new();
    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if index == 0
            && !arg.starts_with("--")
            && looks_like_executable(arg)
            && format_for_path(Path::new(arg)).is_none()
        {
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
                requests.push(open_request(value, cwd)?);
                index += 2;
            }
            other if !other.starts_with('-') => {
                requests.push(open_request(other, cwd)?);
                index += 1;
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
#[path = "requests_tests.rs"]
mod tests;
