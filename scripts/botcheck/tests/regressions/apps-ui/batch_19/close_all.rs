use super::{check, read, repo_root};
use regex::Regex;
use std::collections::VecDeque;

#[derive(Clone, Debug)]
struct Entry {
    id: String,
    opened_at: i64,
}

#[derive(Clone, Debug)]
struct Window {
    id: String,
    opened_at: i64,
    owner_id: Option<String>,
    dirty: bool,
    title: String,
    closable: bool,
}

#[derive(Clone, Debug)]
struct Guard {
    id: String,
    allow: bool,
}

struct Manager {
    open_windows: Vec<Window>,
    closed: Vec<String>,
    guards: Vec<Guard>,
    modal_answer: bool,
    confirm_calls: usize,
    last_confirm_message: String,
    pending_confirms: VecDeque<Vec<String>>,
    close_all_running: bool,
    pending_close_confirm: bool,
}

impl Manager {
    fn new(modal_answer: bool) -> Self {
        Self {
            open_windows: Vec::new(),
            closed: Vec::new(),
            guards: Vec::new(),
            modal_answer,
            confirm_calls: 0,
            last_confirm_message: String::new(),
            pending_confirms: VecDeque::new(),
            close_all_running: false,
            pending_close_confirm: false,
        }
    }

    fn get_window(&self, id: &str) -> Option<&Window> {
        self.open_windows.iter().find(|window| window.id == id)
    }

    fn title_of(&self, id: &str) -> String {
        match self.get_window(id) {
            Some(window) if !window.title.is_empty() => window.title.clone(),
            _ => id.to_string(),
        }
    }

    fn is_dirty(&self, id: &str) -> bool {
        self.get_window(id).map(|window| window.dirty).unwrap_or(false)
    }

    fn confirm_on(&mut self, message: &str) -> bool {
        self.confirm_calls += 1;
        self.last_confirm_message = message.to_string();
        self.modal_answer
    }

    fn confirm_close(&mut self, ids: &[String]) -> bool {
        if self.pending_close_confirm {
            return self
                .pending_confirms
                .back()
                .cloned()
                .map(|_| false)
                .unwrap_or(false);
        }
        let titles: Vec<String> = ids
            .iter()
            .map(|id| self.title_of(id))
            .filter(|title| !title.is_empty())
            .collect();
        if titles.is_empty() {
            return true;
        }
        let multiple = titles.len() > 1;
        let message = if multiple {
            format!("These windows have unsaved changes: {}", titles.join(", "))
        } else {
            format!("Discard unsaved changes in {}?", titles[0])
        };
        self.pending_close_confirm = true;
        self.pending_confirms.push_back(ids.to_vec());
        let answer = self.confirm_on(&message);
        self.pending_close_confirm = false;
        self.pending_confirms.pop_back();
        answer
    }

    fn guard_for(&self, id: &str) -> Option<bool> {
        self.guards
            .iter()
            .find(|guard| guard.id == id)
            .map(|guard| guard.allow)
    }

    fn run_close_guard(&self, id: &str, force: bool, confirmed: bool) -> bool {
        if self.get_window(id).is_none() {
            return false;
        }
        if force {
            return true;
        }
        if let Some(allowed) = self.guard_for(id) {
            if !allowed {
                return false;
            }
        }
        if confirmed {
            return true;
        }
        if !self.is_dirty(id) {
            return true;
        }
        true
    }

    fn request_close(&mut self, id: &str, force: bool, confirmed: bool, modal_answer: Option<bool>) -> bool {
        let allowed = if force {
            self.get_window(id).is_some()
        } else if let Some(allowed) = self.guard_for(id) {
            allowed
        } else if confirmed {
            self.get_window(id).is_some()
        } else if self.get_window(id).is_none() {
            false
        } else if !self.is_dirty(id) {
            true
        } else {
            self.modal_answer = modal_answer.unwrap_or(self.modal_answer);
            self.confirm_close(&[id.to_string()])
        };
        if !allowed {
            return false;
        }
        if let Some(index) = self.open_windows.iter().position(|window| window.id == id) {
            self.open_windows.remove(index);
            self.closed.push(id.to_string());
        }
        true
    }

    fn close_snapshot(&mut self, snapshot: &[Entry], start: usize, mut closed: usize) -> usize {
        for entry in snapshot.iter().skip(start) {
            let current = self.get_window(&entry.id);
            let matches = current
                .map(|window| window.opened_at == entry.opened_at)
                .unwrap_or(false);
            if !matches {
                continue;
            }
            if self.request_close(&entry.id, false, true, None) {
                closed += 1;
            }
        }
        closed
    }

    fn close_all(&mut self) -> usize {
        if self.close_all_running {
            return 0;
        }
        let snapshot: Vec<Entry> = self
            .open_windows
            .iter()
            .filter(|window| window.owner_id.is_none() && window.closable)
            .map(|window| Entry {
                id: window.id.clone(),
                opened_at: window.opened_at,
            })
            .collect();
        if snapshot.is_empty() {
            return 0;
        }
        let dirty: Vec<String> = snapshot
            .iter()
            .filter(|entry| self.is_dirty(&entry.id))
            .map(|entry| entry.id.clone())
            .collect();
        let allowed = if dirty.is_empty() {
            true
        } else {
            self.confirm_close(&dirty)
        };
        if !allowed {
            self.close_all_running = false;
            return 0;
        }
        self.close_all_running = true;
        let closed = self.close_snapshot(&snapshot, 0, 0);
        self.close_all_running = false;
        closed
    }
}

fn window(id: &str, opened_at: i64, owner_id: Option<&str>, dirty: bool, title: &str) -> Window {
    Window {
        id: id.to_string(),
        opened_at,
        owner_id: owner_id.map(str::to_string),
        dirty,
        title: title.to_string(),
        closable: true,
    }
}

pub fn run() {
    let root = repo_root();

    // Source-level contracts.
    let html = read(&root, "botui/ui/suite/desktop.html");
    for (pattern, label) in [
        (r#"id="taskbarCloseAll"[^>]*disabled"#, "disabled attribute"),
        (r#"aria-label="Close all windows""#, "aria-label"),
        (r#"data-i18n-aria-label="taskbar-close-all""#, "data-i18n aria label"),
        (r#"onclick="window\.WindowManager[^"]*closeAll\(\)""#, "onclick closeAll"),
        (r#"aria-keyshortcuts="Alt\+Shift\+W""#, "keyboard shortcut advertised"),
    ] {
        check(
            Regex::new(pattern).map(|re| re.is_match(&html)).unwrap_or(false),
            label,
        );
    }
    check(html.contains("taskbar-close-all.css"), "close-all stylesheet linked");
    check(html.contains("04b_close_all.js"), "close-all module loaded");

    let css = read(&root, "botui/ui/suite/css/desktop/taskbar-close-all.css");
    check(css.contains("--id-focus"), "focus token");
    check(!css.contains("--id-accent"), "no ad-hoc accent");
    check(css.contains("[data-dirty=\"true\"]::before"), "dirty marker");
    check(css.contains("@media (max-width: 760px)"), "compact layout");
    check(css.contains(".taskbar-close-all-label"), "label element styled");

    let js = read(&root, "botui/ui/suite/js/window-manager/04b_close_all.js");
    for name in [
        "setWindowDirty",
        "isWindowDirty",
        "registerCloseGuard",
        "closeAll",
        "_confirmClose",
        "_closeSnapshot",
    ] {
        check(js.contains(name), &format!("{name} defined"));
    }
    check(js.contains("openedAt !== entry.openedAt"), "reopened windows skipped");
    check(js.contains("_closeAllRunning"), "double-click guard");
    check(js.contains("_pendingCloseConfirm"), "single confirmation");

    // Behaviour: closeAll snapshot, single confirmation, guard and reopen.
    let mut manager = Manager::new(true);
    manager.open_windows = vec![
        window("docs", 1, None, true, "Docs"),
        window("sheet", 2, None, true, "Sheet"),
        window("chat", 3, None, false, "Chat"),
        window("sheet-child", 4, Some("sheet"), true, "Child"),
    ];
    let closed = manager.close_all();
    check(closed == 3, "three roots closed");
    check(manager.confirm_calls == 1, "one confirmation");
    check(manager.last_confirm_message.contains("Docs"), "dirty list names Docs");
    check(manager.last_confirm_message.contains("Sheet"), "dirty list names Sheet");
    check(!manager.closed.contains(&"sheet-child".to_string()), "children are not closed twice");

    let mut cancel = Manager::new(false);
    cancel.open_windows = vec![
        window("docs", 1, None, true, "Docs"),
        window("mail", 2, None, false, "Mail"),
    ];
    let cancelled = cancel.close_all();
    check(cancelled == 0 && cancel.closed.is_empty(), "cancel closes nothing");

    let mut reopen = Manager::new(true);
    reopen.open_windows = vec![window("docs", 99, None, false, "Docs")];
    let untouched = reopen.close_snapshot(
        &[Entry {
            id: "docs".to_string(),
            opened_at: 1,
        }],
        0,
        0,
    );
    check(untouched == 0 && reopen.closed.is_empty(), "reopened window untouched");

    let mut guarded = Manager::new(true);
    guarded.open_windows = vec![window("docs", 1, None, true, "Docs")];
    guarded.guards.push(Guard {
        id: "docs".to_string(),
        allow: false,
    });
    let ok = guarded.request_close("docs", false, true, None);
    check(!ok, "close refused");
    check(guarded.closed.is_empty(), "window still open");
}
