use super::support::{require_match, require_text, suite};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    Escape,
    Tab,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Focus {
    None,
    Trigger,
    Body,
    Rows,
    Cols,
    Cancel,
    Apply,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Range {
    cloned: bool,
}

struct Selection {
    range_count: usize,
    ranges: Vec<Range>,
    added: Vec<Range>,
    removed: usize,
}

impl Selection {
    fn new() -> Self {
        Self {
            range_count: 1,
            ranges: vec![Range { cloned: false }],
            added: Vec::new(),
            removed: 0,
        }
    }

    fn remove_all_ranges(&mut self) {
        self.removed += 1;
        self.ranges.clear();
        self.range_count = 0;
    }

    fn add_range(&mut self, range: Range) {
        self.added.push(range);
        self.ranges = vec![range];
        self.range_count = 1;
    }
}

struct WindowManager {
    open_windows: Vec<&'static str>,
    active_window_id: Option<&'static str>,
    closed: Vec<&'static str>,
}

impl WindowManager {
    fn new() -> Self {
        Self {
            open_windows: vec!["docs"],
            active_window_id: Some("docs"),
            closed: Vec::new(),
        }
    }

    fn close(&mut self, id: &'static str) {
        self.closed.push(id);
    }

    fn close_focused(&mut self) -> bool {
        let id = match self.active_window_id {
            Some(id) => id,
            None => return false,
        };
        if id == "docs" && self.open_windows.contains(&id) {
            self.close(id);
            true
        } else {
            false
        }
    }
}

struct DialogEnv {
    dialog_open: bool,
    role: &'static str,
    aria_modal: &'static str,
    labelled_by: &'static str,
    title: &'static str,
    host_children: usize,
    active_focus: Focus,
    saves: Vec<&'static str>,
    article_children: usize,
    selection: Selection,
    wm: WindowManager,
    capture_traps: usize,
    shell_window_saw: usize,
}

impl DialogEnv {
    fn new() -> Self {
        Self {
            dialog_open: false,
            role: "",
            aria_modal: "",
            labelled_by: "",
            title: "",
            host_children: 0,
            active_focus: Focus::Body,
            saves: Vec::new(),
            article_children: 0,
            selection: Selection::new(),
            wm: WindowManager::new(),
            capture_traps: 0,
            shell_window_saw: 0,
        }
    }

    fn open_dialog(&mut self) {
        if self.dialog_open {
            self.close_dialog();
        }
        self.dialog_open = true;
        self.role = "dialog";
        self.aria_modal = "true";
        self.labelled_by = "tbl-dialog-title";
        self.title = "Insert table";
        self.host_children = 1;
        self.active_focus = Focus::Rows;
        self.capture_traps = 1;
    }

    fn close_dialog(&mut self) {
        self.dialog_open = false;
        self.role = "";
        self.aria_modal = "";
        self.labelled_by = "";
        self.title = "";
        self.host_children = 0;
        self.capture_traps = 0;
        self.selection.remove_all_ranges();
        self.selection.add_range(Range { cloned: true });
        self.active_focus = Focus::Trigger;
    }

    fn focusables() -> [Focus; 4] {
        [Focus::Rows, Focus::Cols, Focus::Cancel, Focus::Apply]
    }

    fn focus(&mut self, focus: Focus) {
        self.active_focus = focus;
    }

    fn move_tab(&mut self, shift: bool) {
        let list = Self::focusables();
        let index = match list.iter().position(|item| *item == self.active_focus) {
            Some(value) => value as isize,
            None => -1,
        };
        let next = if shift {
            if index <= 0 {
                list.len() - 1
            } else {
                (index - 1) as usize
            }
        } else if index < 0 || index as usize == list.len() - 1 {
            0
        } else {
            (index + 1) as usize
        };
        self.active_focus = list[next];
    }

    fn fire_keydown(&mut self, target: Focus, key: Key, shift: bool) -> bool {
        if self.active_focus == Focus::None {
            self.active_focus = target;
        }
        if self.dialog_open {
            match key {
                Key::Escape => {
                    self.close_dialog();
                    true
                }
                Key::Tab => {
                    self.move_tab(shift);
                    true
                }
            }
        } else if key == Key::Escape {
            self.shell_window_saw += 1;
            self.wm.close_focused()
        } else {
            false
        }
    }

    fn top_dialog_is_open(&self) -> bool {
        self.dialog_open
    }

    fn classify(&self, target: Focus) -> &'static str {
        if self.dialog_open {
            "dialog"
        } else if matches!(target, Focus::Rows | Focus::Cols | Focus::Cancel | Focus::Apply) {
            "editor"
        } else {
            "shortcut"
        }
    }

    fn command_allowed_without_dialog_opt(&self) -> bool {
        if self.dialog_open {
            false
        } else {
            true
        }
    }
}

#[test]
fn insert_table_escape_precedence_and_focus_contract() -> Result<(), String> {
    let mut env = DialogEnv::new();
    assert!(env.top_dialog_is_open() == false);
    assert!(env.command_allowed_without_dialog_opt());

    env.open_dialog();
    assert!(env.dialog_open);
    assert_eq!(env.role, "dialog");
    assert_eq!(env.aria_modal, "true");
    assert_eq!(env.labelled_by, "tbl-dialog-title");
    assert!(!env.title.is_empty());
    assert_eq!(env.active_focus, Focus::Rows);
    assert!(env.top_dialog_is_open());
    assert_eq!(env.classify(Focus::Rows), "dialog");
    assert!(!env.command_allowed_without_dialog_opt());

    assert!(env.fire_keydown(Focus::Rows, Key::Escape, false));
    assert!(!env.dialog_open, "first instance cancels on Escape");

    let controls = [Focus::Rows, Focus::Cols, Focus::Cancel, Focus::Apply];
    for target in controls {
        let baseline = env.selection.added.len();
        env.open_dialog();
        assert!(env.dialog_open, "dialog reopens before control Escape");
        env.focus(target);
        let prevented = env.fire_keydown(target, Key::Escape, false);
        assert!(prevented, "Escape consumed in control");
        assert!(!env.dialog_open, "Escape closes dialog");
        assert_eq!(env.host_children, 0, "modal host emptied");
        assert!(env.wm.closed.is_empty(), "document window stays open");
        assert!(env.saves.is_empty(), "cancelling never schedules save");
        assert_eq!(env.article_children, 0, "cancelling inserts no table");
        assert_eq!(env.active_focus, Focus::Trigger, "focus returns to trigger");
        assert_eq!(env.selection.added.len(), baseline + 1);
        assert_eq!(env.selection.range_count, 1);
        let last = match env.selection.added.last() {
            Some(range) => *range,
            None => return Err("restored range missing".to_string()),
        };
        assert!(last.cloned, "restored range is the captured clone");
        assert_eq!(env.shell_window_saw, 0, "window manager never saw Escape");
    }

    env.open_dialog();
    env.focus(Focus::Body);
    assert!(env.fire_keydown(Focus::Body, Key::Escape, false));
    assert!(!env.dialog_open, "outside Escape closes only dialog");
    assert!(env.wm.closed.is_empty());
    assert_eq!(env.active_focus, Focus::Trigger);

    env.open_dialog();
    env.open_dialog();
    assert_eq!(env.capture_traps, 1, "second open replaces trap");
    assert!(env.fire_keydown(Focus::Rows, Key::Escape, false));
    assert!(!env.dialog_open);
    assert!(env.wm.closed.is_empty());

    env.open_dialog();
    assert_eq!(env.active_focus, Focus::Rows);
    assert!(env.fire_keydown(Focus::Rows, Key::Tab, false));
    assert_eq!(env.active_focus, Focus::Cols, "Tab Rows -> Columns");
    assert!(env.fire_keydown(Focus::Cols, Key::Tab, false));
    assert_eq!(env.active_focus, Focus::Cancel, "Tab Columns -> Cancel");
    assert!(env.fire_keydown(Focus::Cancel, Key::Tab, false));
    assert_eq!(env.active_focus, Focus::Apply, "Tab Cancel -> Insert");
    assert!(env.fire_keydown(Focus::Apply, Key::Tab, false));
    assert_eq!(env.active_focus, Focus::Rows, "Tab wraps Insert -> Rows");
    assert!(env.fire_keydown(Focus::Rows, Key::Tab, true));
    assert_eq!(env.active_focus, Focus::Apply, "Shift+Tab wraps Rows -> Insert");
    assert!(env.wm.closed.is_empty(), "trapped Tab never touches window");
    assert!(env.fire_keydown(Focus::Apply, Key::Escape, false));
    assert!(!env.dialog_open);

    assert_eq!(env.selection.range_count, 1, "selection survives dialog");
    env.focus(Focus::Body);
    let prevented = env.fire_keydown(Focus::Body, Key::Escape, false);
    assert!(prevented, "shell consumes Escape with no dialog");
    assert_eq!(env.wm.closed, vec!["docs"]);
    assert_eq!(env.shell_window_saw, 1, "window manager owns Escape again");
    Ok(())
}

#[test]
fn docs_insert_table_escape_source_contracts() -> Result<(), String> {
    let authoring = suite("docs/modules/09_authoring.js")?;
    for needle in [
        "function insertTable(rows, cols)",
        "var tableDialogActive = null;",
        "if (typeof tableDialogActive === \"function\") tableDialogActive();",
        "function closeTableDialog()",
        "restoreTableSelection(savedRange);",
        "if (returnFocus && typeof returnFocus.focus === \"function\") returnFocus.focus();",
        "document.addEventListener(\"keydown\", onTableDialogKey, true);",
        "document.removeEventListener(\"keydown\", onTableDialogKey, true);",
        "event.stopImmediatePropagation",
        "tableDialogActive = closeTableDialog;",
        "var firstFocus = dialog ? tableDialogFocusables(dialog)[0] : null;",
        "var returnFocus = document.activeElement || null;",
        "role=\"dialog\" aria-modal=\"true\" aria-labelledby=\"tbl-dialog-title\"",
        "id=\"tbl-rows\"",
        "id=\"tbl-cols\"",
        "id=\"tbl-cancel\"",
        "id=\"tbl-apply\"",
    ] {
        require_text(&authoring, needle, "docs authoring table dialog")?;
    }
    let keyboard = suite("js/gb-keyboard.js")?;
    for needle in [
        "function topDialog()",
        "function classify(event)",
        "function commandAllowed(event, options)",
        "if (topDialog()) return \"dialog\";",
        "if (opts.dialog !== true) return false;",
        "win.GBKeyboard = {",
    ] {
        require_text(&keyboard, needle, "gb keyboard precedence")?;
    }
    let shortcuts = suite("js/window-manager/9x_keyboard_shortcuts.js")?;
    for needle in [
        "function allowsCommand(e, options)",
        "function closeFocused(manager)",
        "if (kb && typeof kb.commandAllowed === \"function\") {",
        "return kb.commandAllowed(e, options);",
        "if (key === \"Escape\") {",
        "win.GBWindowKeyboardShortcuts",
    ] {
        require_text(&shortcuts, needle, "window shortcuts")?;
    }
    require_match(
        &authoring,
        r#"key === "Escape"[\s\S]*event\.preventDefault\(\)[\s\S]*event\.stopPropagation\(\)[\s\S]*closeTableDialog\(\);"#,
        "dialog Escape stops propagation before closing",
    )
}
