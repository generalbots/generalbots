use super::support::{
    locale_all_ftl, require_match, require_text, suite, LOCALES,
};

fn braces_balanced(source: &str) -> bool {
    let chars: Vec<char> = source.chars().collect();
    let mut depth: i64 = 0;
    let mut i = 0;
    let mut quote = '\0';
    let mut line_comment = false;
    let mut block_comment = false;
    while i < chars.len() {
        let c = chars[i];
        let next = match chars.get(i + 1) {
            Some(value) => *value,
            None => '\0',
        };
        if line_comment {
            if c == '\n' {
                line_comment = false;
            }
            i += 1;
            continue;
        }
        if block_comment {
            if c == '*' && next == '/' {
                block_comment = false;
                i += 1;
            }
            i += 1;
            continue;
        }
        if quote != '\0' {
            if c == '\\' && i + 1 < chars.len() {
                i += 2;
                continue;
            }
            if c == quote {
                quote = '\0';
            }
            i += 1;
            continue;
        }
        if c == '/' && next == '/' {
            line_comment = true;
            i += 2;
            continue;
        }
        if c == '/' && next == '*' {
            block_comment = true;
            i += 2;
            continue;
        }
        if c == '\'' || c == '"' || c == '`' {
            quote = c;
            i += 1;
            continue;
        }
        if c == '{' {
            depth += 1;
        } else if c == '}' {
            depth -= 1;
            if depth < 0 {
                return false;
            }
        }
        i += 1;
    }
    depth == 0 && quote == '\0' && !block_comment
}

#[derive(Clone)]
struct Win {
    id: String,
    minimized: bool,
    display: bool,
    sheet: bool,
}

struct Compact {
    ids: Vec<String>,
    active: String,
}

struct Shell {
    width: i32,
    wins: Vec<Win>,
    active: Option<String>,
    compact: Option<Compact>,
    drawer: bool,
    fail_launch: bool,
    launches: usize,
    body: String,
    retry: bool,
}

impl Shell {
    fn new(width: i32) -> Self {
        Self {
            width,
            wins: Vec::new(),
            active: None,
            compact: None,
            drawer: false,
            fail_launch: false,
            launches: 0,
            body: String::new(),
            retry: false,
        }
    }

    fn index(&self, id: &str) -> Option<usize> {
        self.wins.iter().position(|win| win.id == id)
    }

    fn drawer_open(&mut self) {
        self.drawer = true;
    }

    fn open_tile(&mut self, id: &str) {
        self.drawer = false;
        self.open_deep_link(id);
    }

    fn open_deep_link(&mut self, id: &str) {
        if let Some(index) = self.index(id) {
            if self.wins[index].minimized {
                self.toggle_minimize(id);
            }
            let in_compact = matches!(
                self.compact
                    .as_ref()
                    .map(|state| state.ids.iter().any(|item| item == id)),
                Some(true)
            );
            let is_active = matches!(
                self.compact.as_ref().map(|state| state.active == id),
                Some(true)
            );
            if in_compact && !is_active {
                self.activate_compact(id);
            } else {
                if let Some(index) = self.index(id) {
                    if !self.wins[index].minimized {
                        self.wins[index].display = true;
                    }
                }
                self.active = Some(id.to_string());
            }
            return;
        }
        self.launches += 1;
        let sheet = self.width <= 768;
        self.wins.push(Win {
            id: id.to_string(),
            minimized: false,
            display: true,
            sheet,
        });
        self.active = Some(id.to_string());
        if self.fail_launch {
            self.retry = true;
            self.body = "<div class=\"gb-state gb-state-error\" role=\"status\" aria-live=\"polite\"><p>The request failed. Check your connection and try again.</p><button data-gb-launch-retry=\"1\">Retry</button></div>".to_string();
        } else {
            self.retry = false;
            self.body = "<div class=\"app-content\">App ready</div>".to_string();
        }
        self.sync_compact();
    }

    fn sync_compact(&mut self) {
        let ids: Vec<String> = self
            .wins
            .iter()
            .filter(|win| !win.minimized)
            .map(|win| win.id.clone())
            .collect();
        let should_compact = self.width <= 768 && ids.len() >= 2;
        if !should_compact {
            if self.compact.is_some() {
                self.compact = None;
                for win in &mut self.wins {
                    if !win.minimized {
                        win.display = true;
                    }
                }
            }
            return;
        }
        let active = match &self.active {
            Some(current) if ids.iter().any(|item| item == current) => current.clone(),
            _ => ids[0].clone(),
        };
        if self.compact.is_none() {
            self.compact = Some(Compact {
                ids: ids.clone(),
                active: active.clone(),
            });
        } else if let Some(state) = self.compact.as_mut() {
            state.ids = ids;
            state.active = active.clone();
        }
        self.activate_compact(&active);
    }

    fn is_compact(&self) -> bool {
        self.compact.is_some()
    }

    fn activate_compact(&mut self, id: &str) -> bool {
        let exists = matches!(
            self.compact
                .as_ref()
                .map(|state| state.ids.iter().any(|item| item == id)),
            Some(true)
        );
        if !exists {
            return false;
        }
        if let Some(state) = self.compact.as_mut() {
            state.active = id.to_string();
        }
        for win in &mut self.wins {
            if !win.minimized {
                win.display = win.id == id;
            }
        }
        self.active = Some(id.to_string());
        true
    }

    fn toggle_minimize(&mut self, id: &str) {
        if let Some(index) = self.index(id) {
            if self.wins[index].minimized {
                self.wins[index].minimized = false;
                self.wins[index].display = true;
                self.active = Some(id.to_string());
            } else {
                self.wins[index].minimized = true;
                self.wins[index].display = false;
                if self.active.as_deref() == Some(id) {
                    self.active = None;
                }
            }
        }
    }

    fn visible(&self, id: &str) -> bool {
        match self.index(id) {
            Some(index) => self.wins[index].display && !self.wins[index].minimized,
            None => false,
        }
    }

    fn resize(&mut self, width: i32) {
        self.width = width;
    }

    fn compact_active(&self) -> Option<&str> {
        self.compact.as_ref().map(|state| state.active.as_str())
    }

    fn retry_click(&mut self) {
        if !self.retry {
            return;
        }
        self.launches += 1;
        self.retry = false;
        self.body = "<div class=\"app-content\">App ready</div>".to_string();
    }
}

fn scenario(width: i32) {
    let label = format!("{width}px");
    let mut run = Shell::new(width);

    run.drawer_open();
    assert!(run.drawer, "{label}: opening hamburger opens rail drawer");
    run.open_tile("chat");
    assert!(!run.drawer, "{label}: choosing Chat closes drawer");
    assert!(run.visible("chat"), "{label}: choosing Chat paints visible window");
    let chat_sheet = matches!(run.index("chat"), Some(index) if run.wins[index].sheet);
    assert!(chat_sheet, "{label}: phone window is the sheet");

    run.drawer_open();
    run.open_tile("drive");
    assert!(!run.drawer, "{label}: choosing Drive closes reopened drawer");
    assert!(run.visible("drive"), "{label}: choosing Drive paints visible window");
    assert_eq!(run.wins.len(), 2, "{label}: both apps stay mounted");
    if run.is_compact() {
        assert_eq!(run.compact_active(), Some("drive"), "{label}: Drive active");
        assert!(!run.visible("chat"), "{label}: Chat parked not destroyed");
    } else {
        assert!(run.visible("chat"), "{label}: roomy width keeps Chat visible");
    }

    run.resize(1280);
    run.sync_compact();
    assert!(!run.is_compact(), "{label}: widening leaves single-app mode");
    assert!(run.visible("chat") && run.visible("drive"), "{label}: widening restores both");
    run.resize(width);
    run.sync_compact();
    assert!(run.is_compact(), "{label}: shrinking returns to single-app mode");
    assert_eq!(run.compact_active(), Some("drive"), "{label}: active app survives round trip");
    assert!(run.visible("drive") && !run.visible("chat"), "{label}: round trip parks other app");

    let mut restored = Shell::new(width);
    restored.open_tile("chat");
    restored.toggle_minimize("chat");
    assert!(!restored.visible("chat"), "{label}: minimized restored app hidden");
    restored.drawer_open();
    restored.open_tile("chat");
    assert!(!restored.drawer, "{label}: reopening minimized app closes drawer");
    assert!(restored.visible("chat"), "{label}: reopening minimized app visible");
    assert_eq!(restored.active.as_deref(), Some("chat"), "{label}: reopened app owns focus");

    run.drawer_open();
    run.open_tile("chat");
    assert!(run.visible("chat"), "{label}: Chat comes back after Drive");
    assert!(!run.drawer, "{label}: switching apps closes drawer");
}

#[test]
fn edge_4152_mobile_shell_navigation_reopens_and_closes_drawer() {
    let navigation = suite("js/window-manager/06_deeplinks.js");
    let mobile = suite("js/mobile-nav.js");
    let chrome = suite("js/window-manager/03_window_chrome.js");
    let compact = suite("js/window-manager/09_compact_split.js");
    let state = suite("js/window-manager/04_window_state.js");

    assert!(braces_balanced(&navigation), "06_deeplinks.js must parse; brace regression kills deep links");
    require_text(&navigation, "openDeepLink(appId, params, opts) {", "deep-link contract defined");
    require_text(&navigation, "if (rec && rec.isMinimized) this.toggleMinimize(targetId);", "deep link restores minimized window");
    require_text(&navigation, "this._activateCompactWindow(targetId);", "deep link activates parked compact window");
    require_text(&navigation, "data-gb-launch-retry=\"1\"", "launch retry control");
    require_text(&navigation, "gb-state-error-desc", "shared failure copy key");
    require_text(&navigation, "The request failed. Check your connection and try again.", "failure copy fallback");
    require_text(&navigation, "action-retry", "shared retry key");
    require_text(&navigation, "\"Retry\"", "retry fallback label");
    require_text(&navigation, "this._injectBodyContent(targetId,", "retry state injected in body");
    require_text(&mobile, "gb-rail-open", "rail drawer class");
    require_text(&mobile, ".gb-side-app-tile", "rail activation selector includes app tiles");
    require_text(&mobile, "close({ focus: false })", "rail closes without stealing focus");
    require_text(&mobile, "event.key === \"Escape\"", "escape closes rail");
    require_text(&chrome, "gb-window-sheet", "phone window sheet class");
    require_text(&compact, "_parkCompactWindow(", "compact parking helper");
    require_text(&compact, "_showCompactWindow(", "compact show helper");
    require_text(&compact, "_activateCompactWindow(", "compact activation helper");
    require_text(&compact, "_syncCompactLayout()", "compact sync helper");
    require_text(&compact, "_isCompactLayout()", "compact predicate");
    require_text(&state, "toggleMinimize(id)", "minimize implementation");
    require_text(&state, "el.style.display = \"flex\";", "restore display");
    require_text(&state, "el.style.display = \"none\";", "minimize display");

    for locale in LOCALES {
        let catalog = locale_all_ftl(locale);
        require_match(
            &catalog,
            r"(?m)^action-retry\s*=",
            &format!("{locale} carries action-retry"),
        );
        require_match(
            &catalog,
            r"(?m)^gb-state-error-desc\s*=",
            &format!("{locale} carries gb-state-error-desc"),
        );
    }

    scenario(390);
    scenario(650);

    let mut failure = Shell::new(390);
    failure.fail_launch = true;
    failure.drawer_open();
    failure.open_tile("chat");
    assert!(failure.retry, "failed request paints actionable retry state");
    assert!(failure.body.contains("data-gb-launch-retry=\"1\""));
    assert!(failure.body.contains(">Retry<"), "retry control labelled Retry");
    assert!(failure.body.contains("The request failed"), "retry explains failure");
    failure.fail_launch = false;
    failure.retry_click();
    assert!(!failure.retry, "successful retry replaces retry state");
    assert!(failure.body.contains("App ready"), "retried surface paints content");
    assert!(failure.visible("chat"), "window remains visible after retry");
    assert_eq!(failure.launches, 2);
}
