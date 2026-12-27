//! Coordinated Quit for the shared Desktop Edition host (#4179).
//!
//! Every open native window is asked whether it can close before the shared
//! host stops the sidecar. A dirty window cancels the quit so the user keeps
//! working; only when every window approves does the process exit once.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use log::{info, warn};
use tauri::{AppHandle, Emitter, Manager, Runtime, State};

const QUIT_WAIT: Duration = Duration::from_secs(6);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuitDecision {
    Wait,
    Approve,
    Cancel,
}

/// Pure decision rule used by the coordinator and tested offline.
pub fn decide(awaiting: &BTreeSet<String>, decisions: &BTreeMap<String, bool>) -> QuitDecision {
    if decisions.values().any(|allow| !*allow) {
        return QuitDecision::Cancel;
    }
    if awaiting.iter().all(|label| decisions.get(label) == Some(&true)) {
        QuitDecision::Approve
    } else {
        QuitDecision::Wait
    }
}

#[derive(Default)]
struct QuitInner {
    next_request: u64,
    active: Option<u64>,
    awaiting: BTreeSet<String>,
    decisions: BTreeMap<String, bool>,
    cancelled: bool,
}

#[derive(Default)]
pub struct QuitCoordinator {
    inner: Mutex<QuitInner>,
    changed: Condvar,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct QuitStart {
    pub started: bool,
    pub request_id: Option<u64>,
}

impl QuitCoordinator {
    fn start(&self, labels: Vec<String>) -> Option<u64> {
        let Ok(mut inner) = self.inner.lock() else {
            return None;
        };
        if inner.active.is_some() {
            return None;
        }
        inner.next_request = inner.next_request.saturating_add(1);
        let id = inner.next_request;
        inner.active = Some(id);
        inner.awaiting = labels.into_iter().collect();
        inner.decisions.clear();
        inner.cancelled = false;
        Some(id)
    }

    fn record(&self, label: &str, request_id: u64, allow: bool) -> bool {
        let Ok(mut inner) = self.inner.lock() else {
            return false;
        };
        if inner.active != Some(request_id) || !inner.awaiting.contains(label) {
            return false;
        }
        if !allow {
            inner.cancelled = true;
        }
        inner.decisions.insert(label.to_string(), allow);
        self.changed.notify_all();
        true
    }

    fn wait(&self) -> (QuitDecision, Vec<String>) {
        let Ok(mut inner) = self.inner.lock() else {
            return (QuitDecision::Cancel, Vec::new());
        };
        let deadline = Instant::now() + QUIT_WAIT;
        loop {
            let decision = decide(&inner.awaiting, &inner.decisions);
            if decision != QuitDecision::Wait || inner.cancelled {
                let outcome = if inner.cancelled {
                    QuitDecision::Cancel
                } else {
                    decision
                };
                inner.active = None;
                inner.awaiting.clear();
                inner.decisions.clear();
                return (outcome, Vec::new());
            }
            let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                let pending = inner
                    .awaiting
                    .iter()
                    .filter(|label| !inner.decisions.contains_key(*label))
                    .cloned()
                    .collect::<Vec<_>>();
                inner.active = None;
                inner.awaiting.clear();
                inner.decisions.clear();
                if pending.is_empty() {
                    return (QuitDecision::Approve, Vec::new());
                }
                return (QuitDecision::Cancel, pending);
            };
            match self.changed.wait_timeout(inner, remaining) {
                Ok((guard, _)) => inner = guard,
                Err(_) => return (QuitDecision::Cancel, Vec::new()),
            }
        }
    }
}

#[tauri::command]
pub fn desktop_quit_response(
    window: tauri::Window,
    coordinator: State<'_, Arc<QuitCoordinator>>,
    request_id: u64,
    allow: bool,
) -> bool {
    coordinator.record(window.label(), request_id, allow)
}

/// Ask every open app/launcher/settings window to save or confirm; stop the
/// host only when all of them approve. A timeout counts as cancellation so a
/// stuck renderer can never be killed silently.
/// Start a coordinated quit from any host surface (tray, launcher button,
/// menu accelerator). Returns false only when a previous request is active.
pub fn request_quit<R: Runtime>(app: &AppHandle<R>) -> bool {
    match app.try_state::<Arc<QuitCoordinator>>() {
        Some(coordinator) => begin_quit(app, coordinator.inner()).started,
        None => {
            finish_quit(app);
            true
        }
    }
}

fn begin_quit<R: Runtime>(app: &AppHandle<R>, coordinator: &Arc<QuitCoordinator>) -> QuitStart {
    let labels: Vec<String> = app
        .webview_windows()
        .keys()
        .filter(|label| !matches!(label.as_str(), "splash" | "wizard"))
        .cloned()
        .collect();
    if labels.is_empty() {
        info!("quit requested with no open windows: exiting");
        finish_quit(app);
        return QuitStart {
            started: true,
            request_id: None,
        };
    }
    let Some(request_id) = coordinator.start(labels.clone()) else {
        return QuitStart {
            started: false,
            request_id: None,
        };
    };
    for label in &labels {
        if let Some(window) = app.get_webview_window(label) {
            if let Err(error) = window.emit(
                "gb-quit-request",
                serde_json::json!({ "requestId": request_id }),
            ) {
                warn!("could not ask {label} to confirm quit: {error}");
                coordinator.record(label, request_id, true);
            }
        } else {
            coordinator.record(label, request_id, true);
        }
    }
    let coordinator_ref = Arc::clone(coordinator);
    let app_handle = app.clone();
    std::thread::spawn(move || {
        let (decision, pending) = coordinator_ref.wait();
        match decision {
            QuitDecision::Approve => finish_quit(&app_handle),
            QuitDecision::Cancel | QuitDecision::Wait => {
                let _ = app_handle.emit("gb-quit-cancelled", serde_json::json!({
                    "pending": pending,
                }));
            }
        }
    });
    QuitStart {
        started: true,
        request_id: Some(request_id),
    }
}

#[tauri::command]
pub fn desktop_request_quit(
    app: tauri::AppHandle,
    coordinator: State<'_, Arc<QuitCoordinator>>,
) -> QuitStart {
    begin_quit(&app, coordinator.inner())
}

fn finish_quit<R: Runtime>(app: &AppHandle<R>) {
    crate::desktop::tray::quit(app);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(items: &[&str]) -> BTreeSet<String> {
        items.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn waits_until_every_window_answers() {
        let awaiting = set(&["gb-app-docs", "gb-app-sheet"]);
        let mut decisions = BTreeMap::new();
        decisions.insert("gb-app-docs".to_string(), true);
        assert_eq!(decide(&awaiting, &decisions), QuitDecision::Wait);
        decisions.insert("gb-app-sheet".to_string(), true);
        assert_eq!(decide(&awaiting, &decisions), QuitDecision::Approve);
    }

    #[test]
    fn one_dirty_window_cancels_the_whole_quit() {
        let awaiting = set(&["gb-app-docs", "gb-app-sheet"]);
        let mut decisions = BTreeMap::new();
        decisions.insert("gb-app-docs".to_string(), true);
        decisions.insert("gb-app-sheet".to_string(), false);
        assert_eq!(decide(&awaiting, &decisions), QuitDecision::Cancel);
    }

    #[test]
    fn unrelated_labels_do_not_count() {
        let awaiting = set(&["gb-app-docs"]);
        let mut decisions = BTreeMap::new();
        decisions.insert("main".to_string(), true);
        assert_eq!(decide(&awaiting, &decisions), QuitDecision::Wait);
    }

    #[test]
    fn duplicate_or_stale_responses_are_ignored() {
        let coordinator = QuitCoordinator::default();
        let id = coordinator
            .start(vec!["gb-app-docs".to_string()])
            .expect("request id");
        assert!(!coordinator.record("gb-app-docs", id + 1, true));
        assert!(!coordinator.record("gb-app-sheet", id, true));
        assert!(coordinator.record("gb-app-docs", id, true));
    }
}
