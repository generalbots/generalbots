use super::common::{read_rel, Checks};
use std::collections::{HashMap, HashSet};

const FALLBACK_CLASS: &str = "window-fullscreen-fallback";
const ACTIVE_CLASS: &str = "window-fullscreen-active";

#[derive(Default)]
struct Dot {
    attrs: HashMap<String, String>,
}

#[derive(Default)]
struct WindowEl {
    classes: HashSet<String>,
    dot: Dot,
}

struct WindowEntry {
    id: String,
    is_fullscreen: bool,
    no_maximize: bool,
}

struct KeyEvent {
    key: String,
    tag: String,
    content_editable: bool,
    editor_closest: bool,
    default_prevented: bool,
}

impl KeyEvent {
    fn new(key: &str) -> Self {
        Self {
            key: key.to_string(),
            tag: "DIV".to_string(),
            content_editable: false,
            editor_closest: false,
            default_prevented: false,
        }
    }

    fn with_tag(mut self, tag: &str) -> Self {
        self.tag = tag.to_string();
        self
    }

    fn with_editor(mut self, editor: bool) -> Self {
        self.editor_closest = editor;
        self
    }

    fn is_typing_target(&self) -> bool {
        matches!(self.tag.as_str(), "INPUT" | "TEXTAREA" | "SELECT")
            || self.content_editable
            || self.editor_closest
    }
}

struct FullscreenHarness {
    elements: HashMap<String, WindowEl>,
    fullscreen_api: HashSet<String>,
    windows: Vec<WindowEntry>,
    fullscreen_element: Option<String>,
    desktop_enabled: bool,
    os_calls: Vec<bool>,
    active_window_id: Option<String>,
}

impl FullscreenHarness {
    fn new() -> Self {
        let mut harness = Self {
            elements: HashMap::new(),
            fullscreen_api: HashSet::new(),
            windows: vec![
                WindowEntry { id: "chat".to_string(), is_fullscreen: false, no_maximize: false },
                WindowEntry { id: "notes".to_string(), is_fullscreen: false, no_maximize: false },
                WindowEntry { id: "settings".to_string(), is_fullscreen: false, no_maximize: false },
                WindowEntry {
                    id: "vibe-newproject".to_string(),
                    is_fullscreen: false,
                    no_maximize: true,
                },
            ],
            fullscreen_element: None,
            desktop_enabled: false,
            os_calls: Vec::new(),
            active_window_id: Some("chat".to_string()),
        };
        harness.make_window_el("chat", true);
        harness.make_window_el("notes", false);
        harness
    }

    fn make_window_el(&mut self, id: &str, fullscreen_api: bool) {
        self.elements.insert(
            format!("window-{id}"),
            WindowEl {
                classes: HashSet::new(),
                dot: Dot::default(),
            },
        );
        if fullscreen_api {
            self.fullscreen_api.insert(format!("window-{id}"));
        }
    }

    fn el_id(id: &str) -> String {
        format!("window-{id}")
    }

    fn strip_window_prefix(el_id: &str) -> Option<String> {
        el_id
            .strip_prefix("window-")
            .map(|rest| rest.to_string())
    }

    fn is_fullscreen(&self, id: &str) -> bool {
        let el_id = Self::el_id(id);
        match self.elements.get(&el_id) {
            Some(el) => {
                self.fullscreen_element.as_deref() == Some(el_id.as_str())
                    || el.classes.contains(FALLBACK_CLASS)
            }
            None => false,
        }
    }

    fn fullscreen_window_id(&self) -> Option<String> {
        if let Some(api_el) = &self.fullscreen_element {
            if let Some(api_id) = Self::strip_window_prefix(api_el) {
                if self.windows.iter().any(|w| w.id == api_id) {
                    return Some(api_id);
                }
            }
        }
        self.elements
            .iter()
            .find(|(_, el)| el.classes.contains(FALLBACK_CLASS))
            .and_then(|(el_id, _)| Self::strip_window_prefix(el_id))
    }

    fn focus(&mut self, id: &str) {
        self.active_window_id = Some(id.to_string());
    }

    fn toggle_fullscreen(&mut self, id: &str) {
        let blocked = match self.windows.iter().find(|w| w.id == id) {
            Some(w) => w.no_maximize,
            None => return,
        };
        if blocked {
            return;
        }
        let el_id = Self::el_id(id);
        match self.elements.get(&el_id) {
            Some(el) if !el.classes.contains("window-settings-modal") => {}
            _ => return,
        }
        let active = self
            .windows
            .iter()
            .find(|w| w.id == id)
            .map(|w| w.is_fullscreen)
            .unwrap_or(false);
        if active || self.is_fullscreen(id) {
            self.exit_fullscreen(id);
        } else {
            self.enter_fullscreen(id);
        }
    }

    fn enter_fullscreen(&mut self, id: &str) {
        let el_id = Self::el_id(id);
        if !self.elements.contains_key(&el_id) {
            return;
        }
        let others: Vec<String> = self
            .windows
            .iter()
            .map(|w| w.id.clone())
            .filter(|other| other != id && self.is_fullscreen(other))
            .collect();
        for other in others {
            self.exit_fullscreen(&other);
        }
        self.sync_chrome(id, true);
        self.focus(id);
        if self.desktop_enabled {
            if let Some(el) = self.elements.get_mut(&el_id) {
                el.classes.insert(FALLBACK_CLASS.to_string());
            }
            self.os_calls.push(true);
            return;
        }
        if self.fullscreen_api.contains(&el_id) {
            self.fullscreen_element = Some(el_id);
            return;
        }
        if let Some(el) = self.elements.get_mut(&el_id) {
            el.classes.insert(FALLBACK_CLASS.to_string());
        }
    }

    fn exit_fullscreen(&mut self, id: &str) {
        let el_id = Self::el_id(id);
        let Some(el) = self.elements.get_mut(&el_id) else {
            return;
        };
        el.classes.remove(FALLBACK_CLASS);
        self.sync_chrome(id, false);
        if self.desktop_enabled {
            self.os_calls.push(false);
        }
        if self.fullscreen_element.as_deref() == Some(el_id.as_str()) {
            self.fullscreen_element = None;
        }
        self.focus(id);
    }

    fn sync_chrome(&mut self, id: &str, active: bool) {
        if let Some(entry) = self.windows.iter_mut().find(|w| w.id == id) {
            entry.is_fullscreen = active;
        }
        let el_id = Self::el_id(id);
        let Some(el) = self.elements.get_mut(&el_id) else {
            return;
        };
        if active {
            el.classes.insert(ACTIVE_CLASS.to_string());
        } else {
            el.classes.remove(ACTIVE_CLASS);
        }
        let key = if active { "window-exit-fullscreen" } else { "window-fullscreen" };
        let text = if active { "Exit fullscreen" } else { "Fullscreen" };
        el.dot.attrs.insert("data-i18n-title".to_string(), key.to_string());
        el.dot.attrs.insert("data-i18n-aria-label".to_string(), key.to_string());
        el.dot
            .attrs
            .insert("aria-pressed".to_string(), if active { "true" } else { "false" }.to_string());
        el.dot.attrs.insert("title".to_string(), text.to_string());
        el.dot.attrs.insert("aria-label".to_string(), text.to_string());
    }

    fn dot_attr(&self, id: &str, name: &str) -> Option<&str> {
        self.elements
            .get(&Self::el_id(id))
            .and_then(|el| el.dot.attrs.get(name))
            .map(String::as_str)
    }

    fn has_class(&self, id: &str, class: &str) -> bool {
        self.elements
            .get(&Self::el_id(id))
            .map(|el| el.classes.contains(class))
            .unwrap_or(false)
    }

    fn window_flag(&self, id: &str) -> bool {
        self.windows
            .iter()
            .find(|w| w.id == id)
            .map(|w| w.is_fullscreen)
            .unwrap_or(false)
    }

    fn key_down(&mut self, event: &mut KeyEvent) {
        if event.key == "Escape" {
            if let Some(id) = self.fullscreen_window_id() {
                event.default_prevented = true;
                self.exit_fullscreen(&id);
            }
            return;
        }
        let is_f11 = event.key == "F11";
        if !is_f11 {
            return;
        }
        if event.is_typing_target() {
            return;
        }
        if let Some(id) = self
            .fullscreen_window_id()
            .or_else(|| self.active_window_id.clone())
        {
            event.default_prevented = true;
            self.toggle_fullscreen(&id);
        }
    }

    fn fullscreen_change(&mut self) {
        if self.desktop_enabled {
            return;
        }
        let api_id = self
            .fullscreen_element
            .as_deref()
            .and_then(Self::strip_window_prefix);
        let flagged: Vec<String> = self
            .windows
            .iter()
            .filter(|w| w.is_fullscreen && Some(w.id.as_str()) != api_id.as_deref())
            .map(|w| w.id.clone())
            .collect();
        for id in flagged {
            if let Some(el) = self.elements.get_mut(&Self::el_id(&id)) {
                el.classes.remove(FALLBACK_CLASS);
            }
            self.sync_chrome(&id, false);
        }
    }
}

#[test]
fn window_fullscreen_contract() {
    let source = read_rel("botui/ui/suite/js/window-manager/08_fullscreen.js");
    let mut checks = Checks::new();
    checks.check(source.contains("window-fullscreen-fallback"), "fallback class pinned");
    checks.check(source.contains("window-fullscreen-active"), "active class pinned");
    checks.check(source.contains("e.key !== \"Escape\""), "Escape handler present");
    checks.check(source.contains("e.key === \"F11\""), "F11 handler present");
    checks.check(
        source.contains("watchDesktopFullscreen"),
        "desktop fullscreen watcher present",
    );

    let mut wm = FullscreenHarness::new();

    // API path
    wm.toggle_fullscreen("chat");
    checks.check_eq(wm.is_fullscreen("chat"), true, "api: window reports fullscreen");
    checks.check(
        !wm.has_class("chat", FALLBACK_CLASS),
        "api: no CSS fallback when browser grants it",
    );
    checks.check(wm.has_class("chat", ACTIVE_CLASS), "api: active class marks window");
    checks.check_eq(wm.dot_attr("chat", "title"), Some("Exit fullscreen"), "api: tooltip flips to exit");
    checks.check_eq(
        wm.dot_attr("chat", "data-i18n-title"),
        Some("window-exit-fullscreen"),
        "api: tooltip key flips",
    );
    checks.check_eq(wm.dot_attr("chat", "aria-pressed"), Some("true"), "api: aria-pressed true");
    checks.check_eq(wm.fullscreen_window_id().as_deref(), Some("chat"), "api: manager resolves window");
    wm.fullscreen_change();
    checks.check_eq(wm.is_fullscreen("chat"), true, "api: own fullscreenchange keeps state");
    wm.toggle_fullscreen("chat");
    checks.check_eq(wm.is_fullscreen("chat"), false, "api: button toggles back out");
    checks.check_eq(wm.dot_attr("chat", "title"), Some("Fullscreen"), "api: tooltip restored on exit");

    // Fallback path
    wm.toggle_fullscreen("notes");
    checks.check(
        wm.has_class("notes", FALLBACK_CLASS),
        "fallback: window covers viewport",
    );
    checks.check_eq(wm.is_fullscreen("notes"), true, "fallback: window reports fullscreen");
    checks.check_eq(
        wm.dot_attr("notes", "data-i18n-title"),
        Some("window-exit-fullscreen"),
        "fallback: control shows exit state",
    );

    // Single fullscreen
    wm.toggle_fullscreen("chat");
    checks.check(
        wm.is_fullscreen("chat") && !wm.is_fullscreen("notes"),
        "single: new fullscreen window releases previous",
    );
    checks.check_eq(wm.dot_attr("notes", "title"), Some("Fullscreen"), "single: released control resets");
    wm.toggle_fullscreen("chat");

    // Desktop API path
    wm.desktop_enabled = true;
    wm.toggle_fullscreen("notes");
    checks.check_eq(wm.os_calls.first().copied(), Some(true), "desktop: OS asked to go fullscreen");
    checks.check(
        wm.has_class("notes", FALLBACK_CLASS),
        "desktop: page hides own desktop chrome",
    );
    wm.toggle_fullscreen("notes");
    checks.check_eq(wm.os_calls.get(1).copied(), Some(false), "desktop: OS released on exit");
    checks.check(
        !wm.has_class("notes", FALLBACK_CLASS),
        "desktop: desktop chrome returns",
    );
    wm.desktop_enabled = false;

    // Keyboard path
    wm.toggle_fullscreen("notes");
    let mut f11 = KeyEvent::new("F11");
    wm.key_down(&mut f11);
    checks.check_eq(wm.is_fullscreen("notes"), false, "keys: F11 leaves fullscreen");
    checks.check(f11.default_prevented, "keys: F11 consumed by shell");
    let mut f11 = KeyEvent::new("F11");
    wm.key_down(&mut f11);
    checks.check_eq(wm.is_fullscreen("notes"), true, "keys: F11 enters fullscreen again");
    let mut typing = KeyEvent::new("F11").with_tag("INPUT");
    wm.key_down(&mut typing);
    checks.check(
        wm.is_fullscreen("notes") && !typing.default_prevented,
        "keys: F11 in text field belongs to field",
    );
    let mut editor = KeyEvent::new("F11").with_editor(true);
    wm.key_down(&mut editor);
    checks.check(
        wm.is_fullscreen("notes") && !editor.default_prevented,
        "keys: F11 in code editor belongs to editor",
    );
    let mut escape = KeyEvent::new("Escape");
    wm.key_down(&mut escape);
    checks.check_eq(wm.is_fullscreen("notes"), false, "keys: Escape leaves fullscreen");
    checks.check(escape.default_prevented, "keys: Escape consumed so modals do not close");

    // Platform sync
    wm.toggle_fullscreen("chat");
    wm.fullscreen_element = None;
    wm.fullscreen_change();
    checks.check_eq(wm.window_flag("chat"), false, "sync: platform exit clears flag");
    checks.check_eq(wm.dot_attr("chat", "title"), Some("Fullscreen"), "sync: control follows exit");
    checks.check(!wm.has_class("chat", ACTIVE_CLASS), "sync: active class removed");

    // Refusals
    wm.toggle_fullscreen("vibe-newproject");
    checks.check_eq(wm.window_flag("vibe-newproject"), false, "popup: noMaximize refuses fullscreen");
    wm.make_window_el("settings", false);
    if let Some(el) = wm.elements.get_mut("window-settings") {
        el.classes.insert("window-settings-modal".to_string());
    }
    wm.toggle_fullscreen("settings");
    checks.check_eq(wm.window_flag("settings"), false, "popup: fixed modal refuses fullscreen");
    checks.finish("window_fullscreen");
}
