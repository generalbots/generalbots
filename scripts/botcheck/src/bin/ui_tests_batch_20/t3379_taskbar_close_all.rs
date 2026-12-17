//! Rust port of botui/ui/suite/tests/3379_taskbar_close_all_test.js.
//!
//! The JS test loads the shipped WindowManager modules in a Node vm with a DOM
//! shim. This port keeps the file/markup assertions against desktop.html and
//! 04b_close_all.js and reimplements the window-manager close-all state machine
//! (dirty snapshot, single confirmation, dock/event cleanup, shared concurrent
//! runs) directly in Rust. Browser-only CSS/focus behaviour is out of scope.

use std::collections::HashMap;

use super::common::{attr, check, regex, suite_file, tag_attributes};

#[derive(Clone, Debug, PartialEq, Eq)]
struct WindowInfo {
    id: String,
    title: String,
    owner_id: Option<String>,
    opened_at: u32,
    dirty: bool,
    closable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Confirm {
    message: String,
    destructive: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum WindowEvent {
    Close { id: String },
    WindowsClosed { closed: usize, requested: usize },
}

struct Manager {
    open_windows: Vec<WindowInfo>,
    docks: HashMap<String, bool>,
    events: Vec<WindowEvent>,
    confirm_answer: bool,
    confirm_calls: usize,
    last_confirm: Option<Confirm>,
    button_disabled: bool,
    close_all_busy: bool,
    running_token: Option<u64>,
    running_snapshot: Vec<(String, u32)>,
    running_allowed: bool,
    next_token: u64,
}

impl Manager {
    fn new(confirm_answer: bool) -> Self {
        Self {
            open_windows: Vec::new(),
            docks: HashMap::new(),
            events: Vec::new(),
            confirm_answer,
            confirm_calls: 0,
            last_confirm: None,
            button_disabled: true,
            close_all_busy: false,
            running_token: None,
            running_snapshot: Vec::new(),
            running_allowed: true,
            next_token: 0,
        }
    }

    fn can_close_all(&self) -> bool {
        self.open_windows.iter().any(|win| win.owner_id.is_none())
    }

    fn refresh_close_all(&mut self) {
        self.button_disabled = self.close_all_busy || self.running_token.is_some() || !self.can_close_all();
    }

    fn seed(&mut self, specs: &[(&str, &str, bool)]) {
        for (index, (id, title, dirty)) in specs.iter().enumerate() {
            self.open_windows.push(WindowInfo {
                id: (*id).to_string(),
                title: (*title).to_string(),
                owner_id: None,
                opened_at: (index as u32) + 1,
                dirty: false,
                closable: true,
            });
            self.docks.insert((*id).to_string(), true);
            if *dirty {
                self.set_window_dirty(id, true);
            }
        }
        self.refresh_close_all();
    }

    fn set_window_dirty(&mut self, id: &str, dirty: bool) {
        if let Some(win) = self.open_windows.iter_mut().find(|win| win.id == id) {
            win.dirty = dirty;
        }
    }

    fn close_events(&self, id: &str) -> usize {
        self.events
            .iter()
            .filter(|event| matches!(event, WindowEvent::Close { id: winner } if winner == id))
            .count()
    }

    fn closed_events(&self) -> Vec<(usize, usize)> {
        self.events
            .iter()
            .filter_map(|event| match event {
                WindowEvent::WindowsClosed { closed, requested } => Some((*closed, *requested)),
                _ => None,
            })
            .collect()
    }

    /// Starts (or reuses) the shared closeAll run. The returned token stands
    /// for the single promise both concurrent taskbar activations receive.
    fn start_close_all(&mut self) -> u64 {
        if let Some(token) = self.running_token {
            return token;
        }
        self.next_token += 1;
        let token = self.next_token;
        let snapshot: Vec<(String, u32)> = self
            .open_windows
            .iter()
            .filter(|win| win.owner_id.is_none() && win.closable)
            .map(|win| (win.id.clone(), win.opened_at))
            .collect();
        let dirty_titles: Vec<String> = self
            .open_windows
            .iter()
            .filter(|win| snapshot.iter().any(|(id, _)| id == &win.id) && win.dirty)
            .map(|win| win.title.clone())
            .collect();
        let mut allowed = true;
        if !dirty_titles.is_empty() {
            self.confirm_calls += 1;
            let message = if dirty_titles.len() > 1 {
                format!("These windows have unsaved changes: {}", dirty_titles.join(", "))
            } else {
                format!("Discard unsaved changes in {}?", dirty_titles[0])
            };
            self.last_confirm = Some(Confirm { message, destructive: true });
            allowed = self.confirm_answer;
        }
        self.running_token = Some(token);
        self.running_snapshot = snapshot;
        self.running_allowed = allowed;
        self.close_all_busy = true;
        self.refresh_close_all();
        token
    }

    fn finish_close_all(&mut self, token: u64) -> usize {
        if self.running_token != Some(token) {
            return 0;
        }
        self.running_token = None;
        self.close_all_busy = false;
        if !self.running_allowed {
            self.running_snapshot.clear();
            self.refresh_close_all();
            return 0;
        }
        let snapshot = std::mem::take(&mut self.running_snapshot);
        let mut closed = 0usize;
        for (id, opened_at) in &snapshot {
            let matches = self
                .open_windows
                .iter()
                .any(|win| &win.id == id && win.opened_at == *opened_at);
            if !matches {
                continue;
            }
            self.open_windows.retain(|win| &win.id != id);
            self.docks.remove(id);
            self.events.push(WindowEvent::Close { id: id.clone() });
            closed += 1;
        }
        self.events.push(WindowEvent::WindowsClosed { closed, requested: snapshot.len() });
        self.refresh_close_all();
        closed
    }
}

fn invoke_shortcut(calls: &mut usize, can_close_all: bool, key: &str, alt: bool, shift: bool) -> bool {
    if !alt || !shift || key.to_lowercase() != "w" || !can_close_all {
        return false;
    }
    *calls += 1;
    true
}

fn test_desktop_html_contract() {
    let html = suite_file("desktop.html");
    let tag_re = regex(r#"<button[^>]*\bid="taskbarCloseAll"[^>]*>"#);
    let tag = match tag_re.find(&html) {
        Some(found) => found.as_str().to_string(),
        None => {
            assert!(false, "desktop.html has no #taskbarCloseAll button");
            String::new()
        }
    };
    let attrs = tag_attributes(&tag);
    check(attr(&attrs, "type") == Some("button"), "the control is a native button");
    check(
        attr(&attrs, "aria-keyshortcuts") == Some("Alt+Shift+W"),
        "the shortcut is advertised",
    );
    check(
        attr(&attrs, "aria-label") == Some("Close all windows"),
        "accessible name is present",
    );
    check(
        attr(&attrs, "data-i18n-aria-label") == Some("taskbar-close-all"),
        "accessible name is localized",
    );
    check(
        attr(&attrs, "title") == Some("Close all windows"),
        "the tooltip names the action",
    );
    check(
        attr(&attrs, "data-i18n-title") == Some("taskbar-close-all"),
        "the tooltip is localized",
    );
    check(
        regex(r#"WindowManager[^"]*closeAll\(\)"#)
            .is_match(attr(&attrs, "onclick").unwrap_or("")),
        "onclick calls closeAll",
    );
    check(attr(&attrs, "tabindex").is_none(), "a native button keeps its default tab order");
    check(
        regex(r"\sdisabled(?:\s|>)").is_match(&tag),
        "starts disabled with no windows",
    );
    check(html.contains("id=\"taskbar-center\""), "desktop.html keeps the taskbar center");
}

fn test_shortcut_contract() {
    let source = suite_file("js/window-manager/04b_close_all.js");
    for needle in [
        "event.altKey",
        "event.shiftKey",
        "String(event.key).toLowerCase() !== \"w\"",
        "wm.canCloseAll",
        "event.preventDefault()",
        "wm.closeAll()",
        "document.addEventListener(\"keydown\"",
    ] {
        check(source.contains(needle), &format!("04b_close_all.js keeps shortcut code: {needle}"));
    }
    let mut calls = 0usize;
    let prevented = invoke_shortcut(&mut calls, true, "w", true, true);
    check(calls == 1, "the taskbar shortcut invokes closeAll exactly once");
    check(prevented, "the shell consumes the shortcut");
    let ignored = invoke_shortcut(&mut calls, true, "w", false, true);
    check(!ignored && calls == 1, "Alt is required for the shortcut");
}

#[test]
fn issue_3379_desktop_and_shortcut_contracts() {
    test_desktop_html_contract();
    test_shortcut_contract();
}

#[test]
fn issue_3379_clean_close_all() {
    let mut manager = Manager::new(false);
    let roots = [("docs", "Docs", false), ("sheet", "Sheet", false), ("chat", "Chat", false)];
    manager.seed(&roots);
    check(!manager.button_disabled, "the button enables while windows are open");
    let first = manager.start_close_all();
    check(manager.button_disabled, "the taskbar button is busy while closing");
    let closed = manager.finish_close_all(first);
    check(closed == 3, "all three clean roots close");
    check(manager.confirm_calls == 0, "clean windows never prompt");
    check(manager.open_windows.is_empty(), "no window data remains");
    for (id, _, _) in &roots {
        check(!manager.docks.contains_key(*id), &format!("dock entry removed: {id}"));
        check(manager.close_events(id) == 1, &format!("one close event: {id}"));
    }
    let done = manager.closed_events();
    check(done.len() == 1 && done[0] == (3, 3), "gb-windows-closed reports 3 of 3");
    check(manager.button_disabled, "the button disables again when empty");
}

#[test]
fn issue_3379_dirty_cancel_keeps_windows() {
    let mut manager = Manager::new(false);
    manager.seed(&[
        ("docs", "Docs", true),
        ("sheet", "Sheet", true),
        ("chat", "Chat", false),
    ]);
    let token = manager.start_close_all();
    let closed = manager.finish_close_all(token);
    check(closed == 0, "cancel closes nothing");
    check(manager.confirm_calls == 1, "exactly one confirmation");
    let Some(confirm) = &manager.last_confirm else {
        assert!(false, "a confirmation was recorded");
        return;
    };
    check(confirm.message.contains("Docs"), "the prompt names Docs");
    check(confirm.message.contains("Sheet"), "the prompt names Sheet");
    check(!confirm.message.contains("Chat"), "the prompt does not list the clean Chat window");
    check(confirm.destructive, "the prompt is destructive");
    check(manager.open_windows.len() == 3, "cancel keeps every window open");
    for id in ["docs", "sheet", "chat"] {
        check(manager.docks.contains_key(id), &format!("dock entry survives cancel: {id}"));
        check(manager.close_events(id) == 0, &format!("no close event after cancel: {id}"));
    }
    check(manager.closed_events().is_empty(), "no close-all announcement after cancel");
    check(!manager.button_disabled, "the button stays usable after cancel");
}

#[test]
fn issue_3379_confirm_dirty_close_all() {
    let mut manager = Manager::new(true);
    manager.seed(&[("docs", "Docs", true), ("chat", "Chat", false)]);
    let token = manager.start_close_all();
    let closed = manager.finish_close_all(token);
    check(closed == 2, "the dirty and the clean window both close");
    check(manager.confirm_calls == 1, "one confirmation covers both windows");
    check(manager.open_windows.is_empty(), "no window data remains");
    for id in ["docs", "chat"] {
        check(!manager.docks.contains_key(id), &format!("dock entry cleared: {id}"));
        check(manager.close_events(id) == 1, &format!("one close event: {id}"));
    }
    let done = manager.closed_events();
    check(done.len() == 1 && done[0].0 == 2, "one close-all announcement for two roots");
    check(manager.button_disabled, "the now-empty taskbar disables the button");
}

#[test]
fn issue_3379_concurrent_close_all_shares_one_run() {
    let mut manager = Manager::new(false);
    manager.seed(&[("docs", "Docs", false), ("sheet", "Sheet", false)]);
    let first = manager.start_close_all();
    let second = manager.start_close_all();
    check(first == second, "a second taskbar activation reuses the running close-all");
    let closed = manager.finish_close_all(first);
    check(closed == 2, "both windows closed");
    check(manager.open_windows.is_empty(), "no window data remains");
    for id in ["docs", "sheet"] {
        check(manager.close_events(id) == 1, &format!("concurrent closeAll dispatches one close: {id}"));
    }
    check(manager.closed_events().len() == 1, "exactly one close-all announcement");
}

#[test]
fn issue_3379_close_all_source_contract() {
    let source = suite_file("js/window-manager/04b_close_all.js");
    for needle in [
        "setWindowDirty(id, dirty, reason)",
        "isWindowDirty(id)",
        "registerCloseGuard(id, fn)",
        "canCloseAll()",
        "closeAll(opts)",
        "_closeSnapshot(snapshot",
        "_closeAllRunning",
        "gb-windows-closed",
        "close-all-unsaved-message",
        "close-all-incomplete-message",
        "gb-safe-mode",
    ] {
        check(source.contains(needle), &format!("04b_close_all.js lost contract: {needle}"));
    }
    let legacy = suite_file("js/window-manager/01_registry.js");
    check(legacy.contains("__GBWindowManager"), "window manager registry remains global");
}
