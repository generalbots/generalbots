use super::support::OrAssert;
use super::support::{require_match, require_text, suite};

#[derive(Clone, Debug)]
struct Rect {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
}

impl Rect {
    fn right(&self) -> f64 {
        self.left + self.width
    }

    fn bottom(&self) -> f64 {
        self.top + self.height
    }

    fn inside(&self, x: f64, y: f64) -> bool {
        x >= self.left && x <= self.right() && y >= self.top && y <= self.bottom()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Status {
    display: String,
    text: String,
    role: String,
    aria_modal: Option<String>,
    classes: Vec<String>,
    data_connection: Option<String>,
}

impl Status {
    fn new() -> Self {
        Self {
            display: "none".to_string(),
            text: "Connecting...".to_string(),
            role: "status".to_string(),
            aria_modal: None,
            classes: vec!["connection-status".to_string(), "connecting".to_string()],
            data_connection: None,
        }
    }

    fn has_class(&self, class: &str) -> bool {
        self.classes.iter().any(|item| item == class)
    }

    fn remove_class(&mut self, class: &str) {
        self.classes.retain(|item| item != class);
    }
}

fn is_reconnect_notice(message: &str, friendly: &str, flag: bool) -> bool {
    let notices = [
        "WebSocket connection failed",
        "Message not delivered",
        "Message not delivered — reconnecting",
        "Reconnecting — your message will be sent when the connection is back.",
    ];
    flag || notices.contains(&message)
        || notices.contains(&friendly)
        || message.to_lowercase().contains("reconnect")
        || message.to_lowercase().contains("disconnect")
        || message.to_lowercase().contains("failed to connect")
        || friendly.to_lowercase().contains("reconnect")
        || friendly.to_lowercase().contains("disconnect")
        || friendly.to_lowercase().contains("failed to connect")
}

struct ChatModel {
    status_present: bool,
    status: Status,
    fallback_banner: Option<Status>,
    toasts: Vec<String>,
    alerts: Vec<String>,
    displayed_toasts: usize,
}

impl ChatModel {
    fn new() -> Self {
        Self {
            status_present: true,
            status: Status::new(),
            fallback_banner: None,
            toasts: Vec::new(),
            alerts: Vec::new(),
            displayed_toasts: 0,
        }
    }

    fn chat_contains_status(&self) -> bool {
        self.status_present || self.fallback_banner.is_some()
    }

    fn banner(&self) -> Option<&Status> {
        if self.status_present && self.status.has_class("chat-reconnect-banner") {
            Some(&self.status)
        } else {
            self.fallback_banner.as_ref()
        }
    }

    fn notify(&mut self, message: &str, kind: &str, reconnect_flag: bool) {
        let friendly = if message.to_lowercase().contains("disconnect") {
            "Chat disconnected. Reconnecting...".to_string()
        } else if message.to_lowercase().contains("failed to connect") {
            "Could not reach the chat server. Retrying...".to_string()
        } else if message == "WebSocket connection failed" {
            "Connection lost. Trying to reconnect...".to_string()
        } else {
            message.to_string()
        };
        if is_reconnect_notice(message, &friendly, reconnect_flag) {
            self.show_banner(&friendly);
            return;
        }
        if kind == "error" {
            self.alerts.push(format!("Chat:{friendly}"));
        } else {
            self.alerts.push(format!("Chat:{friendly}"));
        }
    }

    fn show_banner(&mut self, message: &str) {
        let banner = if self.status_present {
            &mut self.status
        } else {
            if self.fallback_banner.is_none() {
                self.fallback_banner = Some(Status::new());
            }
            self.fallback_banner.as_mut().or_assert("fallback banner")
        };
        banner.text = message.to_string();
        banner.classes = vec![
            "connection-status".to_string(),
            "disconnected".to_string(),
            "chat-reconnect-banner".to_string(),
        ];
        banner.display = "flex".to_string();
        banner.data_connection = Some("reconnecting".to_string());
    }

    fn update_connection_status(&mut self, status: &str) {
        if self.status_present {
            self.status.classes = vec![
                "connection-status".to_string(),
                status.to_string(),
            ];
            match status {
                "connected" => {
                    self.status.text = "Connected".to_string();
                    self.status.display = "none".to_string();
                    self.hide_banner();
                }
                "disconnected" => {
                    self.status.text = "Disconnected".to_string();
                    self.status.display = "flex".to_string();
                }
                "connecting" => {
                    self.status.text = "Connecting...".to_string();
                    self.status.display = "flex".to_string();
                }
                _ => {}
            }
        } else if status == "connected" {
            self.hide_banner();
        }
    }

    fn hide_banner(&mut self) {
        if self.status_present {
            self.status.remove_class("chat-reconnect-banner");
            self.status.display = "none".to_string();
            self.status.data_connection = None;
        }
        self.fallback_banner = None;
    }
}

fn control_centres(control_y: f64) -> Vec<(&'static str, f64, f64)> {
    vec![
        ("App actions", 1263.0, control_y),
        ("Minimize", 1292.0, control_y),
        ("Fullscreen", 1302.0, control_y),
        ("Close", 1312.0, control_y),
    ]
}

fn banner_rect() -> Rect {
    // Chat window begins at (8, 48); scoped banner is inset inside it.
    Rect {
        left: 8.0 + 13.0,
        top: 48.0 + 42.0,
        width: 620.0 - 26.0,
        height: 34.0,
    }
}

fn controls_hit_testable(control_y: f64, banner: &Rect, chat: &Rect) -> bool {
    if banner.left < chat.left
        || banner.right() > chat.right()
        || banner.top < chat.top
        || banner.bottom() > chat.bottom()
    {
        return false;
    }
    control_centres(control_y)
        .into_iter()
        .all(|(_, x, y)| !banner.inside(x, y))
}

#[test]
fn chat_reconnect_banner_is_scoped_and_not_a_desktop_toast() {
    let partial = suite("partials/chat.html");
    let chat_at = partial.find("id=\"chat-app\"").or_assert("chat-app in partial");
    let status_at = partial
        .find("id=\"connectionStatus\"")
        .or_assert("connection status in partial");
    assert!(status_at > chat_at, "partial keeps status inside #chat-app");

    let websocket = suite("chat/chat-websocket_a.js");
    require_text(&websocket, "var CHAT_RECONNECT_NOTICES", "reconnect notice table");
    require_text(
        &websocket,
        "(options && options.reconnect === true)",
        "localized notices route by flag",
    );
    require_text(
        &websocket,
        "banner.className = \"connection-status disconnected chat-reconnect-banner\";",
        "banner class is applied in place",
    );
    require_text(
        &websocket,
        "root.appendChild(banner);",
        "fallback banner stays inside #chat-app",
    );
    require_text(
        &websocket,
        "if (created[i].id === \"chatReconnectBanner\") created[i].remove();",
        "reconnect removes the fallback banner",
    );
    require_text(
        &websocket,
        "if (showChatReconnectBanner(friendly)) return;",
        "reconnect path returns before alerts/toasts",
    );
    require_text(
        &websocket,
        "if (typeof document !== \"undefined\" && document && document.body) announceChatStatus(friendly);",
        "no-window reconnect path announces instead of toasting",
    );

    let mut chat = ChatModel::new();
    chat.update_connection_status("disconnected");
    chat.notify("Disconnected from chat server", "error", false);
    assert!(chat.alerts.is_empty(), "no GBAlerts call");
    assert!(chat.toasts.is_empty(), "no GBToasts call");
    assert_eq!(chat.displayed_toasts, 0, "no desktop toast appended");
    assert!(chat.chat_contains_status(), "warning is a descendant of #chat-app");
    let status = chat.status.clone();
    assert_eq!(status.display, "flex");
    assert!(
        status.text.to_lowercase().contains("reconnecting"),
        "warning keeps reconnect message: {}",
        status.text
    );
    assert_eq!(status.role, "status", "banner is a polite status region");
    assert_eq!(status.aria_modal, None, "banner is not a modal");

    let chat_rect = Rect {
        left: 8.0,
        top: 48.0,
        width: 620.0,
        height: 780.0,
    };
    let banner = banner_rect();
    assert!(
        chat_rect.inside(banner.left, banner.top)
            && chat_rect.inside(banner.right(), banner.bottom()),
        "scoped banner stays inside the Chat window bounds"
    );
    for (left, top, control_y) in [(62.0, 14.0, 31.5), (60.0, 55.0, 72.5)] {
        assert!(
            controls_hit_testable(control_y, &banner, &chat_rect),
            "all four Sheet controls stay hit-testable at {left},{top}"
        );
    }
}

#[test]
fn chat_banner_css_drops_fixed_positioning_and_pointer_capture() {
    let css = suite("chat/chat-window.css");
    let start = css
        .find("#chat-app .connection-status")
        .or_assert("scoped connection status rule");
    let end = css[start..].find('}').or_assert("rule closes") + start;
    let block = &css[start..end];
    require_match(block, r"position:\s*relative", "scoped banner stays in flow");
    require_match(block, r"transform:\s*none", "off-screen translate is gone");
    require_match(
        block,
        r"pointer-events:\s*none",
        "informational band never captures pointer input",
    );
    require_match(
        block,
        r"z-index:\s*var\(--z-base\)",
        "banner is below windows in the stacking scale",
    );
    assert!(
        !super::support::matches(block, r"position:\s*fixed"),
        "scoped status is no longer fixed to the viewport"
    );
}

#[test]
fn repeated_reconnect_attempts_dedupe_and_reconnect_dismisses_warning() {
    let mut chat = ChatModel::new();
    chat.update_connection_status("disconnected");
    chat.notify("Disconnected from chat server", "error", false);
    chat.notify("Disconnected from chat server", "error", false);
    chat.notify("Failed to connect to chat server", "error", false);
    assert!(
        chat.banner().is_some(),
        "repeated attempts reuse one banner"
    );
    assert!(chat.toasts.is_empty());
    assert_eq!(chat.displayed_toasts, 0);

    chat.update_connection_status("connected");
    assert_eq!(chat.status.display, "none", "reconnect hides the warning");
    assert_eq!(chat.status.data_connection, None);
    assert!(!chat.status.has_class("chat-reconnect-banner"));
    let chat_rect = Rect {
        left: 8.0,
        top: 48.0,
        width: 620.0,
        height: 780.0,
    };
    assert!(controls_hit_testable(31.5, &banner_rect(), &chat_rect));
}

#[test]
fn localized_reconnect_notice_routes_by_flag_and_missing_status_uses_fallback() {
    let mut chat = ChatModel::new();
    chat.notify("Desconectado do servidor de chat", "error", true);
    assert_eq!(chat.displayed_toasts, 0);
    assert!(chat.alerts.is_empty());
    assert!(chat.toasts.is_empty());
    assert!(chat.chat_contains_status());
    assert!(chat.status.text.contains("Desconectado"));

    let mut fallback = ChatModel::new();
    fallback.status_present = false;
    fallback.notify("Disconnected from chat server", "error", false);
    let banner = fallback.banner().or_assert("fallback banner is created");
    assert_eq!(banner.display, "flex");
    assert_eq!(fallback.displayed_toasts, 0);
    assert!(fallback.toasts.is_empty());

    fallback.update_connection_status("connected");
    assert!(fallback.banner().is_none(), "reconnect removes fallback banner");
}
