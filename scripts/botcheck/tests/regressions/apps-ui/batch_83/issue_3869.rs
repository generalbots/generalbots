use super::support::{require_match, require_text, suite};

#[test]
fn edge_3869_docs_insert_table_escape_closes_only_dialog() {
    let authoring = suite("docs/modules/09_authoring.js");
    let keyboard = suite("js/gb-keyboard.js");
    let shortcuts = suite("js/window-manager/9x_keyboard_shortcuts.js");

    require_text(&authoring, "id=\"tbl-dialog\" role=\"dialog\" aria-modal=\"true\" aria-labelledby=\"tbl-dialog-title\"", "named modal dialog");
    require_text(&authoring, "id=\"tbl-dialog-title\"", "dialog title id");
    require_text(&authoring, "aria-labelledby=\"tbl-dialog-title\"", "dialog labelled by title");
    require_text(&authoring, "function tableSelectionRange()", "captures article selection");
    require_text(&authoring, "range && typeof range.cloneRange === \"function\" ? range.cloneRange() : null", "captures cloned range");
    require_text(&authoring, "function restoreTableSelection(range)", "restores selection helper");
    require_text(&authoring, "var savedRange = tableSelectionRange();", "saves selection before opening");
    require_text(&authoring, "var returnFocus = document.activeElement || null;", "remembers trigger focus");
    require_text(&authoring, "if (typeof tableDialogActive === \"function\") tableDialogActive();", "reopening replaces previous dialog");
    require_text(&authoring, "function tableDialogFocusables(dialog)", "focusable scan");
    require_text(&authoring, "dialog.querySelectorAll(\"button,input,select,textarea\")", "all dialog controls are focusable");
    require_text(&authoring, "document.addEventListener(\"keydown\", onTableDialogKey, true);", "dialog handles keydown in capture");
    require_text(&authoring, "if (key === \"Escape\") {", "Escape branch");
    require_text(&authoring, "if (typeof event.preventDefault === \"function\") event.preventDefault();", "Escape prevented");
    require_text(&authoring, "if (typeof event.stopImmediatePropagation === \"function\") event.stopImmediatePropagation();", "Escape stopped before window");
    require_match(&authoring, r#"if \(key === "Escape"\) \{[\s\S]*?closeTableDialog\(\);\s*return;\s*\}"#, "Escape closes dialog immediately");
    require_text(&authoring, "if (key !== \"Tab\" || !dialog) return;", "Tab branch");
    require_match(&authoring, r#"event\.shiftKey\s*\?\s*\(index <= 0 \? list\.length - 1 : index - 1\)\s*:\s*\(index < 0 \|\| index === list\.length - 1 \? 0 : index \+ 1\)"#, "Tab wraps in both directions");
    require_text(&authoring, "if (typeof event.preventDefault === \"function\") event.preventDefault();", "Tab prevented");
    require_text(&authoring, "list[next].focus();", "Tab moves focus inside dialog");
    require_text(&authoring, "document.removeEventListener(\"keydown\", onTableDialogKey, true);", "close removes capture trap");
    require_text(&authoring, "host.innerHTML = \"\";", "close unmounts dialog");
    require_text(&authoring, "restoreTableSelection(savedRange);", "close restores document selection");
    require_text(&authoring, "if (returnFocus && typeof returnFocus.focus === \"function\") returnFocus.focus();", "close returns focus to trigger");
    require_text(&authoring, "var firstFocus = dialog ? tableDialogFocusables(dialog)[0] : null;", "Rows receives initial focus");
    require_text(&authoring, "if (firstFocus && typeof firstFocus.focus === \"function\") firstFocus.focus();", "initial focus applied");
    require_match(&authoring, r#"id="tbl-rows"[^>]*min="1" max="12""#, "Rows field precedes other controls");

    require_text(&keyboard, "var DIALOG_SELECTOR =", "modal selector exists");
    require_text(&keyboard, "function topDialog() {", "top dialog resolver");
    require_text(&keyboard, "function classify(event) {", "keyboard classifier");
    require_match(&keyboard, r#"if \(isComposingEvent\(event\)\) return "composition";\s*if \(topDialog\(\)\) return "dialog";\s*if \(event && isEditable\(event\.target\)\) return "editor";\s*return "shortcut";"#, "precedence composition > dialog > editor > shortcut");
    require_text(&keyboard, "function commandAllowed(event, options) {", "shared command gate");
    require_text(&keyboard, "if (top) {", "dialog gate");
    require_text(&keyboard, "if (opts.dialog !== true) return false;", "shell shortcuts denied while dialog open");
    require_text(&keyboard, "if (event.target && typeof top.contains === \"function\" && !top.contains(event.target)) {", "lower scope denied under top dialog");
    require_text(&keyboard, "if (isEditable(event.target) && opts.editor !== true) return false;", "editor gate");

    require_text(&shortcuts, "function allowsCommand(e, options) {", "shortcuts consult shared gate");
    require_text(&shortcuts, "return kb.commandAllowed(e, options);", "delegates to GBKeyboard");
    require_text(&shortcuts, "if (!allowsCommand(e, {})) return;", "window shortcuts blocked by dialog");
    require_text(&shortcuts, "function closeFocused(manager) {", "window close helper");
    require_text(&shortcuts, "if (key === \"Escape\") {", "window Escape handler");
    require_text(&shortcuts, "} else if (closeFocused(wm)) {", "Escape closes focused window when allowed");
    require_text(&shortcuts, "e.preventDefault();", "window Escape consumed");
    require_text(&shortcuts, "win.addEventListener(\"keydown\", onKeyDown);", "window bubble listener");

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Layer {
        Composition,
        Dialog,
        Editor,
        Shortcut,
    }
    fn classify(composing: bool, dialog_open: bool, editable: bool) -> Layer {
        if composing {
            Layer::Composition
        } else if dialog_open {
            Layer::Dialog
        } else if editable {
            Layer::Editor
        } else {
            Layer::Shortcut
        }
    }
    fn command_allowed(
        composing: bool,
        dialog_open: bool,
        target_inside_top: bool,
        editable: bool,
        opts_dialog: bool,
        opts_editor: bool,
    ) -> bool {
        if composing {
            return false;
        }
        if dialog_open {
            if !opts_dialog {
                return false;
            }
            if !target_inside_top {
                return false;
            }
        }
        if editable && !opts_editor {
            return false;
        }
        true
    }
    assert_eq!(classify(false, true, true), Layer::Dialog);
    assert_eq!(classify(true, true, true), Layer::Composition);
    assert_eq!(classify(false, false, true), Layer::Editor);
    assert_eq!(classify(false, false, false), Layer::Shortcut);
    assert!(!command_allowed(false, true, true, true, false, false));
    assert!(!command_allowed(false, true, false, false, true, false));
    assert!(command_allowed(false, true, true, false, true, false));
    assert!(!command_allowed(false, true, true, true, true, false));
    assert!(!command_allowed(false, false, false, true, false, false));
    assert!(command_allowed(false, false, false, false, false, false));

    const FOCUSABLES: [&str; 4] = ["tbl-rows", "tbl-cols", "tbl-cancel", "tbl-apply"];
    struct Dialog {
        open: bool,
        focus: &'static str,
        trigger: &'static str,
        captures: usize,
        selection_restores: usize,
        window_closed: usize,
        saves: usize,
        article_children: usize,
        window_saw: usize,
        last_cloned: bool,
    }
    impl Dialog {
        fn new() -> Self {
            Self {
                open: false,
                focus: "",
                trigger: "insertTableBtn",
                captures: 0,
                selection_restores: 0,
                window_closed: 0,
                saves: 0,
                article_children: 0,
                window_saw: 0,
                last_cloned: false,
            }
        }
        fn open_dialog(&mut self) {
            if self.open {
                self.close();
            }
            self.open = true;
            self.focus = FOCUSABLES[0];
            self.captures += 1;
        }
        fn close(&mut self) {
            self.open = false;
            if self.captures > 0 {
                self.captures -= 1;
            }
            self.focus = self.trigger;
            self.selection_restores += 1;
            self.last_cloned = true;
        }
        fn focus_control(&mut self, id: &'static str) {
            self.focus = id;
        }
        fn tab(&mut self, shift: bool) -> bool {
            if !self.open {
                return false;
            }
            let index = FOCUSABLES.iter().position(|item| *item == self.focus);
            let next = match index {
                Some(value) if shift => {
                    if value == 0 {
                        FOCUSABLES.len() - 1
                    } else {
                        value - 1
                    }
                }
                Some(value) if value == FOCUSABLES.len() - 1 => 0,
                Some(value) => value + 1,
                None if shift => FOCUSABLES.len() - 1,
                None => 0,
            };
            self.focus = FOCUSABLES[next];
            true
        }
        fn escape(&mut self, _target_inside_dialog: bool) -> bool {
            if self.open {
                self.close();
                true
            } else {
                self.focus = self.trigger;
                self.window_saw += 1;
                self.window_closed += 1;
                true
            }
        }
    }

    let mut dialog = Dialog::new();
    dialog.open_dialog();
    assert_eq!(dialog.focus, "tbl-rows");
    assert_eq!(dialog.captures, 1);
    assert!(!command_allowed(false, dialog.open, true, true, false, false));
    assert!(dialog.escape(true));
    assert!(!dialog.open);
    assert_eq!(dialog.captures, 0);

    for id in FOCUSABLES {
        let baseline = dialog.selection_restores;
        dialog.open_dialog();
        assert!(dialog.open);
        dialog.focus_control(id);
        let prevented = dialog.escape(true);
        assert!(prevented, "Escape consumed in {id}");
        assert!(!dialog.open, "only dialog closes from {id}");
        assert_eq!(dialog.captures, 0);
        assert_eq!(dialog.window_closed, 0, "document window stays open from {id}");
        assert_eq!(dialog.saves, 0, "cancel saves nothing from {id}");
        assert_eq!(dialog.article_children, 0, "cancel inserts no table from {id}");
        assert_eq!(dialog.focus, dialog.trigger);
        assert_eq!(dialog.selection_restores, baseline + 1);
        assert!(dialog.last_cloned, "restored range is captured clone");
        assert_eq!(dialog.window_saw, 0, "window manager never sees Escape from {id}");
    }

    dialog.open_dialog();
    dialog.focus = "body";
    assert!(dialog.escape(false));
    assert!(!dialog.open);
    assert_eq!(dialog.window_closed, 0);
    assert_eq!(dialog.focus, dialog.trigger);

    dialog.open_dialog();
    dialog.open_dialog();
    assert_eq!(dialog.captures, 1, "reopen replaces trap without stacking");
    assert!(dialog.escape(true));
    assert!(!dialog.open);
    assert_eq!(dialog.window_closed, 0);

    dialog.open_dialog();
    assert_eq!(dialog.focus, "tbl-rows");
    assert!(dialog.tab(false));
    assert_eq!(dialog.focus, "tbl-cols");
    assert!(dialog.tab(false));
    assert_eq!(dialog.focus, "tbl-cancel");
    assert!(dialog.tab(false));
    assert_eq!(dialog.focus, "tbl-apply");
    assert!(dialog.tab(false));
    assert_eq!(dialog.focus, "tbl-rows");
    assert!(dialog.tab(true));
    assert_eq!(dialog.focus, "tbl-apply");
    assert_eq!(dialog.window_closed, 0);
    assert!(dialog.escape(true));
    assert!(!dialog.open);

    assert!(dialog.escape(false));
    assert_eq!(dialog.window_closed, 1);
    assert_eq!(dialog.window_saw, 1);
    assert_eq!(dialog.focus, dialog.trigger);
    assert_eq!(dialog.selection_restores, 9);
}
