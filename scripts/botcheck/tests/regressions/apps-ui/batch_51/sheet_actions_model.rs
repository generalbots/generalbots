//! Minimal Rust state machine for the shipped Advanced Actions panel helper
//! (`00_registry.js`) and the inline inspector loader used by #3802/#3803.
//!
//! It keeps the same observable contracts as the Node VM fixtures: one
//! delegated dispatcher per host, scoped POSTs, per-window modal hosts,
//! announced errors with Retry, busy double-click suppression, and mount/release
//! on drawer open/close.

use serde_json::{json, Value};

pub const CARDS: [&str; 5] = [
    "find-replace",
    "print-preview",
    "conditional-format",
    "data-validation",
    "chart",
];

pub const ALL_ACTIONS: [&str; 6] = [
    "find-replace",
    "print-preview",
    "conditional-format",
    "data-validation",
    "chart",
    "ai",
];

pub fn endpoint(action: &str) -> Option<&'static str> {
    match action {
        "conditional-format" => Some("/suite/sheet/modals/conditional-format"),
        "data-validation" => Some("/suite/sheet/modals/data-validation"),
        "chart" => Some("/suite/sheet/modals/chart"),
        "print-preview" => Some("/suite/sheet/modals/print-preview"),
        "ai" => Some("/suite/sheet/modals/ai"),
        "find-replace" => Some("/suite/sheet/modals/find-replace"),
        _ => None,
    }
}

pub fn panel_html(actions: &[&str]) -> String {
    let cards: String = actions
        .iter()
        .map(|action| {
            format!(
                "<button type=\"button\" class=\"ss-action-btn ss-action-card\" data-sheet-action=\"{action}\" data-sheet-action-label=\"{action}\"><strong>{action}</strong></button>"
            )
        })
        .collect();
    format!(
        "<div class=\"ss-panel ss-advanced-actions\" id=\"advanced-ranges-panel\" data-sheet-id=\"current\"><h3>Advanced Actions</h3><p class=\"ss-action-status\" data-sheet-action-status role=\"status\" aria-live=\"polite\" aria-atomic=\"true\"></p><div class=\"ss-action-grid\">{cards}</div></div>"
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Area {
    Content,
    Drawer,
}

#[derive(Clone, Default)]
pub struct HostState {
    pub html: String,
    pub actions: Vec<String>,
    pub labels: Vec<(String, String)>,
    pub status: String,
    pub retry: Option<String>,
    pub bound: bool,
    pub listeners: usize,
    pub busy: Vec<String>,
}

impl HostState {
    fn label_for(&self, action: &str) -> String {
        self.labels
            .iter()
            .find(|(name, _)| name == action)
            .map(|(_, label)| label.clone())
            .unwrap_or_else(|| action.to_string())
    }

    fn mount_panel(&mut self, actions: &[&str]) {
        self.html = panel_html(actions);
        self.actions = actions.iter().map(|action| action.to_string()).collect();
        self.labels = actions
            .iter()
            .map(|action| (action.to_string(), action.to_string()))
            .collect();
        self.status.clear();
        self.retry = None;
        self.busy.clear();
        if !self.bound {
            self.bound = true;
            self.listeners += 1;
        }
    }

    fn set_raw_panel(&mut self, actions: &[&str]) {
        self.html = panel_html(actions);
        self.actions = actions.iter().map(|action| action.to_string()).collect();
        self.labels = actions
            .iter()
            .map(|action| (action.to_string(), action.to_string()))
            .collect();
        self.status.clear();
        self.retry = None;
        self.busy.clear();
    }

    fn add_card(&mut self, action: &str, label: &str) {
        self.actions.push(action.to_string());
        self.labels.push((action.to_string(), label.to_string()));
        self.html.push_str(&format!(
            "<button type=\"button\" class=\"ss-action-card\" data-sheet-action=\"{action}\" data-sheet-action-label=\"{label}\">{label}</button>"
        ));
    }

    fn has_action(&self, action: &str) -> bool {
        self.actions.iter().any(|name| name == action)
    }

    fn release(&mut self) {
        if self.bound {
            self.bound = false;
            self.listeners = self.listeners.saturating_sub(1);
        }
    }

    fn clear(&mut self) {
        self.html.clear();
        self.actions.clear();
        self.labels.clear();
        self.status.clear();
        self.retry = None;
        self.busy.clear();
    }
}

pub struct WindowState {
    pub sheet_id: String,
    pub worksheet_index: i32,
    pub content: HostState,
    pub modal_html: String,
    pub drawer_hidden: bool,
    pub drawer_title: String,
    pub drawer_body: HostState,
}

#[derive(Clone)]
pub struct Call {
    pub url: String,
    pub method: String,
    pub body: Option<Value>,
}

enum Outcome {
    Success,
    Fail(String),
    Http(u16),
}

struct Pending {
    window: usize,
    area: Area,
    action: String,
    outcome: Outcome,
}

pub struct Env {
    pub windows: Vec<WindowState>,
    pub calls: Vec<Call>,
    pending: Vec<Pending>,
    fail_next: bool,
    next_status: Option<u16>,
}

impl Env {
    pub fn new(sheet_id: &str, window_count: usize) -> Self {
        let mut windows = Vec::new();
        for _ in 0..window_count {
            let mut content = HostState::default();
            content.html =
                "<div class=\"vg-scroll\" data-grid=\"1\">A1</div>".to_string();
            windows.push(WindowState {
                sheet_id: sheet_id.to_string(),
                worksheet_index: 0,
                content,
                modal_html: String::new(),
                drawer_hidden: true,
                drawer_title: String::new(),
                drawer_body: HostState::default(),
            });
        }
        Self {
            windows,
            calls: Vec::new(),
            pending: Vec::new(),
            fail_next: false,
            next_status: None,
        }
    }

    pub fn fail_next(&mut self) {
        self.fail_next = true;
    }

    pub fn http_status(&mut self, status: u16) {
        self.next_status = Some(status);
    }

    pub fn clear_modal(&mut self, window: usize) {
        self.windows[window].modal_html.clear();
    }

    pub fn set_modal_html(&mut self, window: usize, html: &str) {
        self.windows[window].modal_html = html.to_string();
    }

    pub fn modal_dialog_count(&self, window: usize) -> usize {
        self.windows[window]
            .modal_html
            .matches("ss-test-dialog")
            .count()
    }

    pub fn content_html(&self, window: usize) -> &str {
        &self.windows[window].content.html
    }

    pub fn host(&self, window: usize, area: Area) -> &HostState {
        match area {
            Area::Content => &self.windows[window].content,
            Area::Drawer => &self.windows[window].drawer_body,
        }
    }

    fn host_mut(&mut self, window: usize, area: Area) -> &mut HostState {
        match area {
            Area::Content => &mut self.windows[window].content,
            Area::Drawer => &mut self.windows[window].drawer_body,
        }
    }

    pub fn status(&self, window: usize, area: Area) -> &str {
        &self.host(window, area).status
    }

    pub fn retry_action(&self, window: usize, area: Area) -> Option<String> {
        self.host(window, area).retry.clone()
    }

    pub fn listeners(&self, window: usize, area: Area) -> usize {
        self.host(window, area).listeners
    }

    pub fn bound(&self, window: usize, area: Area) -> bool {
        self.host(window, area).bound
    }

    pub fn mount(&mut self, window: usize, area: Area) {
        self.host_mut(window, area).mount_panel(&ALL_ACTIONS);
    }

    pub fn add_card(&mut self, window: usize, area: Area, action: &str, label: &str) {
        self.host_mut(window, area).add_card(action, label);
    }

    pub fn set_raw_panel(&mut self, window: usize, area: Area, actions: &[&str]) {
        self.host_mut(window, area).set_raw_panel(actions);
    }

    pub fn open_drawer_advanced(&mut self, window: usize) {
        self.calls.push(Call {
            url: "/suite/sheet/fragments/advanced-ranges".to_string(),
            method: "POST".to_string(),
            body: Some(json!({"id": self.windows[window].sheet_id.clone()})),
        });
        let win = &mut self.windows[window];
        win.drawer_hidden = false;
        win.drawer_title = "Advanced Actions".to_string();
        win.drawer_body.mount_panel(&ALL_ACTIONS);
    }

    pub fn close_drawer(&mut self, window: usize) {
        let win = &mut self.windows[window];
        win.drawer_hidden = true;
        win.drawer_title.clear();
        win.drawer_body.release();
        win.drawer_body.clear();
    }

    pub fn dispatch_card(&mut self, window: usize, area: Area, action: &str) -> bool {
        let bounded = {
            let host = self.host(window, area);
            if !host.bound || !host.has_action(action) || host.busy.iter().any(|name| name == action) {
                return false;
            }
            true
        };
        if !bounded {
            return false;
        }
        let label = self.host(window, area).label_for(action);
        let endpoint_url = match endpoint(action) {
            Some(url) => url.to_string(),
            None => {
                let host = self.host_mut(window, area);
                host.status = format!("Not available: {label}");
                host.retry = None;
                return true;
            }
        };
        self.host_mut(window, area).busy.push(action.to_string());
        let body = json!({
            "id": self.windows[window].sheet_id.clone(),
            "worksheet_index": self.windows[window].worksheet_index,
        });
        self.calls.push(Call {
            url: endpoint_url,
            method: "POST".to_string(),
            body: Some(body),
        });
        let outcome = if self.fail_next {
            self.fail_next = false;
            Outcome::Fail("offline".to_string())
        } else if let Some(status) = self.next_status.take() {
            Outcome::Http(status)
        } else {
            Outcome::Success
        };
        self.pending.push(Pending {
            window,
            area,
            action: action.to_string(),
            outcome,
        });
        true
    }

    pub fn click_retry(&mut self, window: usize, area: Area) -> bool {
        let action = match self.host(window, area).retry.clone() {
            Some(action) => action,
            None => return false,
        };
        self.dispatch_card(window, area, &action)
    }

    pub fn settle(&mut self) {
        let pending = std::mem::take(&mut self.pending);
        for item in pending {
            let failure = match item.outcome {
                Outcome::Success => None,
                Outcome::Fail(text) => Some(text),
                Outcome::Http(code) => Some(format!("HTTP {code}")),
            };
            match failure {
                None => {
                    self.windows[item.window].modal_html =
                        "<div class=\"ss-test-dialog\"></div>".to_string();
                    let host = self.host_mut(item.window, item.area);
                    host.status.clear();
                    host.retry = None;
                    host.busy.retain(|name| name != &item.action);
                }
                Some(reason) => {
                    let label = self.host(item.window, item.area).label_for(&item.action);
                    let host = self.host_mut(item.window, item.area);
                    host.status = format!("Error loading panel. {label} · {reason}");
                    host.retry = Some(item.action.clone());
                    host.busy.retain(|name| name != &item.action);
                }
            }
        }
    }
}
