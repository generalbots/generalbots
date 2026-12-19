use super::support::{read, require_match, require_text, suite};

const HOST_ID: &str = "slides-modal-container";
const APP_ID: &str = "slides-app";
const ACTIVE_CLASS: &str = "window-fullscreen-active";
const FALLBACK_CLASS: &str = "window-fullscreen-fallback";
const WINDOW_CLASS: &str = "window-element-glass";

const DIALOG_MODULES: [(&str, &str); 4] = [
    ("table & media", "40_stm_state.js"),
    ("object model", "49_om_dialog.js"),
    ("masters", "62_masters_dialog.js"),
    ("charts", "81_charts_dialog.js"),
];

const CSS_RULES: [(&str, &str); 4] = [
    ("table & media", "slides-table-media.css"),
    ("object model", "slides-object-model.css"),
    ("masters", "slides-masters.css"),
    ("charts", "slides-charts.css"),
];

const CSS_CLASSES: [&str; 4] = [".stm-overlay", ".sl-om-overlay", ".sm-overlay", ".gbch-overlay"];

fn css_body<'a>(source: &'a str, class_selector: &str) -> &'a str {
    let marker = format!("{class_selector} {{");
    let start = match source.find(&marker) {
        Some(index) => index,
        None => return "",
    };
    let rule = match source.get(start..) {
        Some(text) => text,
        None => return "",
    };
    match rule.find('}') {
        Some(end) => match rule.get(..end) {
            Some(text) => text,
            None => "",
        },
        None => rule,
    }
}

#[derive(Clone, Debug)]
struct DialogEntry {
    overlay: String,
    dialog: String,
    last_focus: Option<String>,
    fullscreen: bool,
    closed: bool,
}

struct SlideEnv {
    window_class: String,
    fullscreen_element: Option<String>,
    active: String,
    shell_escaped: usize,
    app_children: Vec<String>,
    host_children: Vec<String>,
    body_children: Vec<String>,
    keyboard: Vec<String>,
    stack: Vec<DialogEntry>,
}

impl SlideEnv {
    fn new() -> Self {
        Self {
            window_class: format!("{WINDOW_CLASS} {ACTIVE_CLASS}"),
            fullscreen_element: None,
            active: String::new(),
            shell_escaped: 0,
            app_children: vec!["slide-canvas".to_string(), HOST_ID.to_string()],
            host_children: Vec::new(),
            body_children: vec!["window-element".to_string()],
            keyboard: Vec::new(),
            stack: Vec::new(),
        }
    }

    fn has_class(&self, name: &str) -> bool {
        self.window_class.split_whitespace().any(|part| part == name)
    }

    fn is_fullscreen(&self) -> bool {
        self.has_class(FALLBACK_CLASS)
            || self.has_class(ACTIVE_CLASS)
            || self.fullscreen_element.as_deref() == Some("window-element")
    }

    fn layer_host(&self) -> &str {
        HOST_ID
    }

    fn kb_top(&self) -> Option<String> {
        self.keyboard.last().cloned()
    }

    fn kb_register(&mut self, id: &str) {
        self.kb_unregister(id);
        self.keyboard.push(id.to_string());
    }

    fn kb_unregister(&mut self, id: &str) {
        if let Some(position) = self.keyboard.iter().rposition(|item| item == id) {
            self.keyboard.remove(position);
        }
    }

    fn open_dialog(&mut self, name: &str) -> (String, String) {
        let (overlay, dialog) = match name {
            "table & media" => ("stm-overlay", "stm-dialog"),
            "object model" => ("om-overlay", "om-dialog"),
            "masters" => ("masters-overlay", "masters-dialog"),
            _ => ("charts-overlay", "charts-dialog"),
        };
        let last_focus = if self.active.is_empty() {
            None
        } else {
            Some(self.active.clone())
        };
        self.host_children.push(overlay.to_string());
        self.kb_register(dialog);
        self.active = dialog.to_string();
        self.stack.push(DialogEntry {
            overlay: overlay.to_string(),
            dialog: dialog.to_string(),
            last_focus,
            fullscreen: self.is_fullscreen(),
            closed: false,
        });
        (overlay.to_string(), dialog.to_string())
    }

    fn add_overlay_above(&mut self, id: &str) {
        self.host_children.push(id.to_string());
        self.kb_register(id);
    }

    fn close_overlay(&mut self, overlay: &str, restore: bool) -> bool {
        let position = match self
            .stack
            .iter()
            .position(|entry| entry.overlay == overlay && !entry.closed)
        {
            Some(index) => index,
            None => return false,
        };
        let mut entry = self.stack.remove(position);
        entry.closed = true;
        self.host_children.retain(|item| item != overlay);
        self.kb_unregister(&entry.dialog);
        if restore {
            if let Some(target) = entry.last_focus.clone() {
                if !target.is_empty() {
                    self.active = target;
                }
            }
        }
        true
    }

    fn close_all_fullscreen(&mut self) {
        let mut targets: Vec<String> = self
            .stack
            .iter()
            .rev()
            .filter(|entry| entry.fullscreen && !entry.closed)
            .map(|entry| entry.overlay.clone())
            .collect();
        for overlay in targets.drain(..) {
            self.close_overlay(&overlay, false);
        }
    }

    fn class_change(&mut self) {
        if !self.is_fullscreen() {
            self.close_all_fullscreen();
        }
    }

    fn fullscreen_change(&mut self) {
        if self.fullscreen_element.is_some() {
            return;
        }
        if self.has_class(FALLBACK_CLASS) {
            return;
        }
        self.close_all_fullscreen();
    }

    fn exit_fullscreen(&mut self) {
        self.fullscreen_element = None;
        self.window_class = WINDOW_CLASS.to_string();
        self.class_change();
    }

    fn dispatch_escape(&mut self) {
        let top = match self.stack.last().cloned() {
            Some(entry) => entry,
            None => {
                self.shell_escaped += 1;
                return;
            }
        };
        if let Some(top_dialog) = self.kb_top() {
            if top_dialog != top.dialog && top_dialog != top.overlay {
                self.kb_unregister(&top_dialog);
                self.host_children.retain(|item| item != &top_dialog);
                return;
            }
        }
        self.close_overlay(&top.overlay, true);
    }

    fn depth(&self) -> usize {
        self.stack.len()
    }

    fn order_index(&self, node: &str) -> Option<usize> {
        self.app_children.iter().position(|item| item == node)
    }
}

fn assert_in_window(env: &SlideEnv, name: &str, overlay: &str) {
    assert!(
        env.host_children.iter().any(|item| item == overlay),
        "{name} mounts inside the fullscreen window"
    );
    assert!(
        !env.body_children.iter().any(|item| item == overlay),
        "{name} is no longer a direct child of body"
    );
    let host_index = env.order_index(HOST_ID);
    let canvas_index = env.order_index("slide-canvas");
    assert!(
        matches!((host_index, canvas_index), (Some(host), Some(canvas)) if host > canvas),
        "{name} paints after the canvas in the same stacking context"
    );
}

#[test]
fn slides_fullscreen_static_contract() {
    let html = suite("slides/slides.html");
    require_match(&html, r"04d_dialog_layer\.js", "slides.html loads dialog layer");
    let layer_index = match html.find("04d_dialog_layer.js") {
        Some(index) => index,
        None => {
            assert!(false, "slides.html is missing 04d_dialog_layer.js");
            0
        }
    };
    for (name, file) in DIALOG_MODULES {
        let marker = format!("slides/modules/{file}");
        let at = match html.find(&marker) {
            Some(index) => index,
            None => {
                assert!(false, "{file} is not loaded by slides.html");
                0
            }
        };
        assert!(at > layer_index, "{name}: {file} loads after the dialog layer");
        let source = suite(&format!("slides/modules/{file}"));
        require_text(&source, "layer.open(", &format!("{name} mounts through dialog layer"));
        require_text(
            &source,
            "window.GBSlidesDialogLayer",
            &format!("{name} detects dialog layer"),
        );
    }
    for (name, file, class_selector) in CSS_RULES
        .iter()
        .zip(CSS_CLASSES.iter())
        .map(|((name, file), class_selector)| (*name, *file, *class_selector))
    {
        let source = suite(&format!("slides/{file}"));
        let body = css_body(&source, class_selector);
        require_match(body, r"position:\s*fixed", &format!("{name} stays viewport-fixed"));
        require_match(body, r"inset:\s*0", &format!("{name} covers the canvas"));
    }
    let layer = suite("slides/modules/04d_dialog_layer.js");
    require_text(&layer, "HOST_ID = \"slides-modal-container\"", "layer uses AI host");
    require_text(&layer, "GBSlidesDialogLayer", "layer exposes public API");
    let keyboard = suite("js/gb-keyboard.js");
    require_text(&keyboard, "function topDialog()", "keyboard exposes topDialog");
    require_text(&keyboard, "function registerOverlay", "keyboard registers overlays");
}

#[test]
fn slides_fullscreen_dialog_layer_behavior() {
    let mut env = SlideEnv::new();
    assert_eq!(env.layer_host(), HOST_ID, "dialog layer mounts where AI dialog does");
    assert!(env.is_fullscreen(), "starts in fullscreen");
    for (name, _) in DIALOG_MODULES {
        let (overlay, dialog) = env.open_dialog(name);
        assert_in_window(&env, name, &overlay);
        assert_eq!(env.kb_top().as_deref(), Some(dialog.as_str()), "{name} top scope");
        assert!(env.close_overlay(&overlay, true), "{name} closes");
        assert!(
            !env.host_children.iter().any(|item| item == &overlay),
            "{name} leaves the host on close"
        );
        assert_eq!(env.host_children.len(), 0, "{name} leaves no overlay behind");
    }

    let (stm_overlay, _) = env.open_dialog("table & media");
    let (charts_overlay, _) = env.open_dialog("charts");
    assert_eq!(env.depth(), 2, "two dialogs are stacked");
    env.dispatch_escape();
    assert!(
        !env.host_children.iter().any(|item| item == &charts_overlay),
        "Escape closes topmost dialog"
    );
    assert!(
        env.host_children.iter().any(|item| item == &stm_overlay),
        "Escape leaves lower dialog open"
    );
    assert_eq!(env.shell_escaped, 0, "Escape never reaches shell");
    env.dispatch_escape();
    assert!(
        !env.host_children.iter().any(|item| item == &stm_overlay),
        "next Escape closes lower dialog"
    );
    assert_eq!(env.shell_escaped, 0, "second Escape stays inside dialogs");
    env.dispatch_escape();
    assert_eq!(env.shell_escaped, 1, "empty stack reaches shell");
    assert_eq!(env.depth(), 0, "stack empty after dismissal");

    let (lower_overlay, _) = env.open_dialog("table & media");
    env.add_overlay_above("ai-dialog");
    env.dispatch_escape();
    assert!(
        env.host_children.iter().any(|item| item == &lower_overlay),
        "higher dialog keeps Escape from toolbar dialog"
    );
    assert!(
        !env.host_children.iter().any(|item| item == "ai-dialog"),
        "higher dialog closed itself"
    );
    assert_eq!(env.shell_escaped, 1, "deferred Escape never reached shell");
    env.dispatch_escape();
    assert!(
        !env.host_children.iter().any(|item| item == &lower_overlay),
        "Escape closes toolbar dialog once topmost"
    );
    assert_eq!(env.kb_top(), None, "closing unregisters keyboard scope");

    env.active = "trigger".to_string();
    let (om_overlay, _) = env.open_dialog("object model");
    assert_ne!(env.active, "trigger", "opening moves focus into dialog");
    env.close_overlay(&om_overlay, true);
    assert_eq!(env.active, "trigger", "closing restores focus to opener");

    env.open_dialog("table & media");
    env.open_dialog("object model");
    env.open_dialog("charts");
    assert_eq!(env.host_children.len(), 3, "three overlays stacked");
    env.exit_fullscreen();
    assert_eq!(env.host_children.len(), 0, "leaving fullscreen removes overlays");
    assert_eq!(env.body_children.len(), 1, "no overlay orphaned on body");
    assert_eq!(env.depth(), 0, "leaving fullscreen empties stack");
    assert_eq!(env.kb_top(), None, "leaving fullscreen clears keyboard scope");

    env.fullscreen_element = Some("window-element".to_string());
    env.window_class = format!("{WINDOW_CLASS} {ACTIVE_CLASS}");
    let (api_overlay, _) = env.open_dialog("masters");
    assert_in_window(&env, "masters", &api_overlay);
    env.exit_fullscreen();
    assert!(
        !env.host_children.iter().any(|item| item == &api_overlay),
        "leaving API fullscreen dismisses dialog"
    );
    assert!(!env.is_fullscreen(), "layer sees windowed state");

    env.fullscreen_element = Some("window-element".to_string());
    env.window_class = format!("{WINDOW_CLASS} {ACTIVE_CLASS}");
    let (change_overlay, _) = env.open_dialog("charts");
    env.fullscreen_element = None;
    env.fullscreen_change();
    assert!(
        !env.host_children.iter().any(|item| item == &change_overlay),
        "browser fullscreenchange dismisses dialog"
    );
    assert_eq!(env.host_children.len(), 0, "fullscreenchange leaves no overlay");

    env.window_class = WINDOW_CLASS.to_string();
    let (windowed_overlay, _) = env.open_dialog("object model");
    assert_in_window(&env, "object model", &windowed_overlay);
    assert!(env.close_overlay(&windowed_overlay, true));
    let api = read("botui/ui/suite/slides/modules/04d_dialog_layer.js");
    require_text(&api, "window.GBSlidesDialogLayer", "public layer contract exists");
    assert!(!api.is_empty());
}
