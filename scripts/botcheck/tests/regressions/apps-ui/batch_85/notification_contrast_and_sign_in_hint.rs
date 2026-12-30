use super::support::{read, reject_match, require_match, require_text, suite};
use regex::Regex;
use std::collections::HashMap;

fn rule_block(css: &str, selector: &str) -> String {
    let needle = format!("{selector} {{");
    let start = match css.find(&needle) {
        Some(pos) => pos,
        None => {
            assert!(false, "missing rule {selector}");
            return String::new();
        }
    };
    let open = match css[start..].find('{') {
        Some(pos) => start + pos,
        None => return String::new(),
    };
    let close = match css[open..].find('}') {
        Some(pos) => open + pos,
        None => {
            assert!(false, "unterminated rule for {selector}");
            return String::new();
        }
    };
    css[open + 1..close].to_string()
}

fn token_map(css: &str, dark: bool) -> HashMap<String, String> {
    let marker = ":root[data-color-scheme=\"dark\"]";
    let text = if dark {
        match css.find(marker) {
            Some(pos) => &css[pos..],
            None => "",
        }
    } else {
        match css.find(marker) {
            Some(pos) => &css[..pos],
            None => css,
        }
    };
    let mut map = HashMap::new();
    let rx = match Regex::new(r"--id-([a-z0-9-]+):\s*(#[0-9a-fA-F]{3,8})\s*;") {
        Ok(rx) => rx,
        Err(_) => return map,
    };
    for cap in rx.captures_iter(text) {
        let name = match cap.get(1) {
            Some(value) => value.as_str().to_string(),
            None => continue,
        };
        let value = match cap.get(2) {
            Some(value) => value.as_str().to_string(),
            None => continue,
        };
        map.insert(name, value);
    }
    map
}

fn channel(value: f64) -> f64 {
    let normalized = value / 255.0;
    if normalized <= 0.03928 {
        normalized / 12.92
    } else {
        ((normalized + 0.055) / 1.055).powf(2.4)
    }
}

fn luminance(hex: &str) -> f64 {
    let raw = hex.trim_start_matches('#');
    let expanded = if raw.len() == 3 {
        raw.chars().flat_map(|c| [c, c]).collect::<String>()
    } else {
        raw.to_string()
    };
    if expanded.len() < 6 {
        return 0.0;
    }
    let red = match u8::from_str_radix(&expanded[0..2], 16) {
        Ok(value) => value,
        Err(_) => 0,
    };
    let green = match u8::from_str_radix(&expanded[2..4], 16) {
        Ok(value) => value,
        Err(_) => 0,
    };
    let blue = match u8::from_str_radix(&expanded[4..6], 16) {
        Ok(value) => value,
        Err(_) => 0,
    };
    0.2126 * channel(f64::from(red))
        + 0.7152 * channel(f64::from(green))
        + 0.0722 * channel(f64::from(blue))
}

fn contrast(foreground: &str, background: &str) -> f64 {
    let a = luminance(foreground);
    let b = luminance(background);
    let high = a.max(b);
    let low = a.min(b);
    (high + 0.05) / (low + 0.05)
}

#[derive(Clone, Copy, PartialEq)]
enum Session {
    SignedOut,
    Pending,
    SignedIn,
}

#[derive(Clone)]
struct Toast {
    method: String,
    title: String,
    body: String,
    kind: String,
}

#[derive(Clone)]
struct LocalEntry {
    id: String,
    title: String,
    message: String,
    kind: String,
}

struct Collab {
    session: Session,
    token: String,
    public_mode: bool,
    toasts: Vec<Toast>,
    timers: usize,
    poll_hint_shown: bool,
    local: Vec<LocalEntry>,
    server_feed: Vec<String>,
    badge_text: String,
    badge_display: String,
    center_html: String,
}

impl Collab {
    fn new(session: Session) -> Self {
        Self {
            session,
            token: String::new(),
            public_mode: false,
            toasts: Vec::new(),
            timers: 0,
            poll_hint_shown: false,
            local: Vec::new(),
            server_feed: Vec::new(),
            badge_text: String::new(),
            badge_display: "none".to_string(),
            center_html: String::new(),
        }
    }

    fn session_pending(&self) -> bool {
        self.session == Session::Pending
    }

    fn session_authenticated(&self) -> bool {
        self.session == Session::SignedIn
    }

    fn has_session(&self) -> bool {
        if !self.token.is_empty() {
            return true;
        }
        if self.session_authenticated() {
            return true;
        }
        if self.session_pending() {
            return true;
        }
        !self.token.is_empty()
    }

    fn show_poll_hint_once(&mut self) {
        if self.poll_hint_shown || self.session_pending() {
            return;
        }
        self.poll_hint_shown = true;
        if self.public_mode {
            return;
        }
        self.toasts.push(Toast {
            method: "showEphemeral".to_string(),
            title: "Please sign in first.".to_string(),
            body: String::new(),
            kind: "info".to_string(),
        });
    }

    fn update_badge(&mut self) {
        let unread = self.local.len() + self.server_feed.len();
        if unread > 0 {
            self.badge_text = if unread > 9 {
                "9+".to_string()
            } else {
                unread.to_string()
            };
            self.badge_display = "inline-flex".to_string();
        } else {
            self.badge_display = "none".to_string();
        }
    }

    fn reconcile_sign_in_hint(&mut self) -> usize {
        if !self.session_authenticated() {
            return 0;
        }
        self.poll_hint_shown = false;
        let before = self.local.len();
        self.local.retain(|entry| {
            !(entry.kind == "info"
                && entry.message.is_empty()
                && entry.title == "Please sign in first.")
        });
        let removed = before - self.local.len();
        if removed > 0 {
            self.update_badge();
        }
        removed
    }

    fn schedule(&mut self, _ms: u64) -> bool {
        if !self.has_session() {
            self.show_poll_hint_once();
            return false;
        }
        self.reconcile_sign_in_hint();
        self.timers += 1;
        true
    }

    fn open_center(&mut self) {
        let total = self.local.len() + self.server_feed.len();
        if total == 0 {
            self.center_html = "<div class=\"gb-nc-list\" role=\"list\"><div class=\"gb-nc-empty\">No notifications</div></div>".to_string();
        } else {
            self.center_html = format!(
                "<div class=\"gb-nc-list\" role=\"list\">{} items</div>",
                total
            );
        }
    }
}

#[test]
fn edge_4154_notification_contrast_and_sign_in_hint() {
    let tokens = read("botui/ui/suite/identity/tokens.css");
    for (scheme, dark) in [("light", false), ("dark", true)] {
        let map = token_map(&tokens, dark);
        let surface = match map.get("surface-solid") {
            Some(value) => value.clone(),
            None => String::new(),
        };
        require_match(&surface, r"^#[0-9a-fA-F]{6}$", &format!("{scheme} panel surface is solid"));
        for name in ["ink", "text", "muted", "accent-text"] {
            let foreground = match map.get(name) {
                Some(value) => value.clone(),
                None => String::new(),
            };
            require_match(
                &foreground,
                r"^#[0-9a-fA-F]{6}$",
                &format!("{scheme} --id-{name} is solid"),
            );
            let ratio = contrast(&foreground, &surface);
            assert!(
                ratio >= 4.5,
                "{scheme} --id-{name} on panel is {ratio:.2}:1 (<4.5)"
            );
        }
    }

    let css = suite("js/chrome.css");
    let panel = rule_block(&css, ".gb-notification-center");
    require_match(&panel, r"background:\s*var\(--id-surface-solid\)", "panel background");
    require_match(&panel, r"color:\s*var\(--id-text\)", "panel text token");
    require_match(&panel, r"border:\s*1px solid var\(--id-line\)", "panel border token");
    require_match(&panel, r"border-radius:\s*var\(--id-radius-panel\)", "panel radius token");
    require_match(&panel, r"box-shadow:\s*var\(--id-shadow-float\)", "panel shadow token");
    reject_match(&panel, r"#[0-9a-f]{3,8}", "panel hardcoded colour");
    reject_match(&panel, r"rgba\(22, 24, 34", "panel old dark surface");
    require_match(&panel, r"overflow-y:\s*auto", "panel scrolls");

    let title = rule_block(&css, ".gb-nc-title");
    let message = rule_block(&css, ".gb-nc-msg");
    let time = rule_block(&css, ".gb-nc-time");
    let action = rule_block(&css, ".gb-nc-actions button");
    let delivered = rule_block(&css, ".gb-nc-state-delivered");
    let focus = rule_block(&css, ".gb-nc-actions button:focus-visible");
    require_match(&title, r"color:\s*var\(--id-ink\)", "row title ink");
    require_match(&message, r"color:\s*var\(--id-text\)", "row body text");
    require_match(&time, r"color:\s*var\(--id-muted\)", "row time muted");
    require_match(&action, r"color:\s*var\(--id-ink\)", "action label ink");
    require_match(&action, r"border:\s*1px solid var\(--id-line\)", "action themed outline");
    require_match(&delivered, r"color:\s*var\(--id-accent-text\)", "New badge accent text");
    require_match(&focus, r"box-shadow:\s*var\(--id-focus\)", "focus ring token");

    let media = match css.find("@media (max-width: 420px)") {
        Some(pos) => &css[pos..],
        None => "",
    };
    assert!(!media.is_empty(), "narrow-viewport media query must exist");
    require_match(&media, r"width:\s*calc\(100vw - 24px\)", "390px panel width");
    require_match(&media, r"max-height:\s*min\(60vh, calc\(100vh - 64px\)\)", "390px panel max-height");

    let helpers = suite("js/collab-comments/01_helpers.js");
    let toasts_source = suite("js/gb-toasts.js");
    let center_source = suite("js/gb-notification-center.js");
    for needle in [
        "function sessionPending()",
        "function hasSession()",
        "if (sessionPending()) return true;",
        "function reconcileSignInHint()",
        "retireLocal",
        "showEphemeral",
        "cloud-settings-signin-first",
        "__BOT_IS_PUBLIC__",
    ] {
        require_text(&helpers, needle, "collab helper contract");
    }
    for needle in [
        "function showEphemeral",
        "ephemeral: true",
        "function retireLocal",
        "notifications-empty",
        "No notifications",
        "function updateBadge",
        "badge.style.display = \"none\"",
    ] {
        require_text(&toasts_source, needle, "toast store contract");
    }
    require_text(&center_source, "gb-nc-empty", "empty state class");

    let mut pending = Collab::new(Session::Pending);
    assert!(pending.session_pending());
    assert!(pending.has_session());
    assert!(pending.schedule(1000));
    assert_eq!(pending.toasts.len(), 0);
    assert_eq!(pending.timers, 1);

    let mut signed_out = Collab::new(Session::SignedOut);
    assert!(!signed_out.has_session());
    assert!(!signed_out.schedule(1000));
    assert_eq!(signed_out.toasts.len(), 1);
    assert_eq!(signed_out.toasts[0].method, "showEphemeral");
    assert_eq!(signed_out.toasts[0].title, "Please sign in first.");
    assert_eq!(signed_out.toasts[0].body, "");
    assert_eq!(signed_out.toasts[0].kind, "info");
    assert!(!signed_out.schedule(1000));
    assert_eq!(signed_out.toasts.len(), 1);
    assert_eq!(signed_out.timers, 0);

    let mut public = Collab::new(Session::SignedOut);
    public.public_mode = true;
    assert!(!public.schedule(1000));
    assert_eq!(public.toasts.len(), 0);
    assert_eq!(public.timers, 0);

    let mut seeded = Collab::new(Session::SignedIn);
    seeded.local = vec![
        LocalEntry {
            id: "stale-hint".to_string(),
            title: "Please sign in first.".to_string(),
            message: String::new(),
            kind: "info".to_string(),
        },
        LocalEntry {
            id: "genuine-share".to_string(),
            title: "Shared with you".to_string(),
            message: "alice shared a document".to_string(),
            kind: "info".to_string(),
        },
    ];
    seeded.server_feed = vec!["server-row".to_string()];
    seeded.update_badge();
    assert_eq!(seeded.local.len(), 2);
    assert_eq!(seeded.server_feed.len(), 1);
    assert_eq!(seeded.badge_text, "3");
    assert_eq!(seeded.reconcile_sign_in_hint(), 1);
    assert_eq!(seeded.local.len(), 1);
    assert_eq!(seeded.local[0].id, "genuine-share");
    assert_eq!(seeded.server_feed.len(), 1);
    assert_eq!(seeded.badge_text, "2");
    assert_eq!(seeded.reconcile_sign_in_hint(), 0);

    let before = seeded.local.len();
    seeded.session = Session::SignedOut;
    seeded.schedule(1000);
    assert_eq!(seeded.local.len(), before);
    assert_eq!(seeded.server_feed.len(), 1);

    let mut empty = Collab::new(Session::SignedIn);
    empty.update_badge();
    empty.open_center();
    assert!(empty.center_html.contains("No notifications"));
    assert!(empty.center_html.contains("gb-nc-empty"));
    assert_eq!(empty.badge_display, "none");
}
