const GRACE_MS: i64 = 350;

#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub id: usize,
    pub node_type: i32,
    pub tag_name: String,
    pub is_content_editable: bool,
    pub hidden: bool,
    pub aria_hidden: Option<String>,
    pub display: Option<String>,
    pub contenteditable_attr: Option<String>,
    pub has_contains: bool,
    pub contains_ids: Vec<usize>,
}

impl Target {
    pub fn new(id: usize, tag: &str) -> Self {
        Self {
            id,
            node_type: 1,
            tag_name: tag.to_string(),
            is_content_editable: false,
            hidden: false,
            aria_hidden: None,
            display: None,
            contenteditable_attr: None,
            has_contains: false,
            contains_ids: Vec::new(),
        }
    }

    fn get_attribute(&self, name: &str) -> Option<&str> {
        match name {
            "aria-hidden" => self.aria_hidden.as_deref(),
            "contenteditable" => self.contenteditable_attr.as_deref(),
            _ => None,
        }
    }

    fn is_visible(&self) -> bool {
        if self.hidden {
            return false;
        }
        if self.get_attribute("aria-hidden") == Some("true") {
            return false;
        }
        if self.display.as_deref() == Some("none") {
            return false;
        }
        true
    }

    fn contains(&self, node: &Target) -> bool {
        self.contains_ids.contains(&node.id)
    }
}

pub fn is_editable(node: Option<&Target>) -> bool {
    let node = match node {
        Some(node) => node,
        None => return false,
    };
    if node.node_type != 1 {
        return false;
    }
    if node.is_content_editable {
        return true;
    }
    let tag = node.tag_name.to_uppercase();
    if tag == "INPUT" || tag == "TEXTAREA" || tag == "SELECT" {
        return true;
    }
    if let Some(value) = node.get_attribute("contenteditable") {
        if value != "false" {
            return true;
        }
    }
    false
}

#[derive(Clone, Debug)]
pub struct Event {
    key: String,
    key_code: i32,
    which: i32,
    is_composing: bool,
    target: Option<Target>,
    pub default_prevented: bool,
    stop_immediate: bool,
}

impl Event {
    pub fn key_event(key: &str, target: Target) -> Self {
        Self {
            key: key.to_string(),
            key_code: 0,
            which: 0,
            is_composing: false,
            target: Some(target),
            default_prevented: false,
            stop_immediate: false,
        }
    }

    pub fn composition_event(target: Target) -> Self {
        Self {
            key: String::new(),
            key_code: 0,
            which: 0,
            is_composing: false,
            target: Some(target),
            default_prevented: false,
            stop_immediate: false,
        }
    }

    pub fn with_key_code(mut self, key_code: i32) -> Self {
        self.key_code = key_code;
        self
    }
}

pub struct Doc {
    pub active_element: Option<Target>,
    pub dialogs: Vec<Target>,
}

pub struct Win {
    pub commands: usize,
    command_listener: bool,
}

impl Win {
    pub fn new() -> Self {
        Self {
            commands: 0,
            command_listener: true,
        }
    }
}

pub struct Keyboard {
    composing: bool,
    last_composition_end: i64,
    armed_enter: bool,
    clock: i64,
}

impl Keyboard {
    pub fn new() -> Self {
        Self {
            composing: false,
            last_composition_end: 0,
            armed_enter: false,
            clock: 0,
        }
    }

    fn now(&self) -> i64 {
        self.clock
    }

    pub fn is_tracked_composing(&self) -> bool {
        self.composing
    }

    fn is_composing_event(&self, event: &Event) -> bool {
        if event.is_composing {
            return true;
        }
        if event.key_code == 229 || event.which == 229 {
            return true;
        }
        if self.composing {
            return true;
        }
        if self.armed_enter
            && event.key == "Enter"
            && self.now() - self.last_composition_end <= GRACE_MS
        {
            return true;
        }
        false
    }

    pub fn top_dialog(&self, doc: &Doc) -> Option<Target> {
        let mut top: Option<Target> = None;
        for dialog in &doc.dialogs {
            if dialog.is_visible() {
                top = Some(dialog.clone());
            }
        }
        top
    }

    pub fn classify(&self, event: &Event, doc: &Doc) -> &'static str {
        if self.is_composing_event(event) {
            return "composition";
        }
        if self.top_dialog(doc).is_some() {
            return "dialog";
        }
        if is_editable(event.target.as_ref()) {
            return "editor";
        }
        "shortcut"
    }

    pub fn command_allowed(
        &self,
        event: &Event,
        dialog_opt_in: bool,
        editor_opt_in: bool,
        doc: &Doc,
    ) -> bool {
        if self.is_composing_event(event) {
            return false;
        }
        if let Some(top) = self.top_dialog(doc) {
            if !dialog_opt_in {
                return false;
            }
            if let Some(target) = &event.target {
                if top.has_contains && !top.contains(target) {
                    return false;
                }
            }
        }
        if is_editable(event.target.as_ref()) && !editor_opt_in {
            return false;
        }
        true
    }

    fn clear_armed_enter(&mut self) {
        self.armed_enter = false;
    }

    fn arm_enter(&mut self) {
        self.clear_armed_enter();
        self.armed_enter = true;
    }

    fn on_composition_start(&mut self) {
        self.composing = true;
        self.clear_armed_enter();
    }

    fn on_composition_end(&mut self) {
        self.composing = false;
        self.last_composition_end = self.now();
        self.arm_enter();
    }

    pub fn reset(&mut self) {
        self.composing = false;
        self.clear_armed_enter();
    }

    fn stop_command_key(event: &mut Event, prevent_default: bool) {
        if prevent_default {
            event.default_prevented = true;
        }
        event.stop_immediate = true;
    }

    fn on_key_down_capture(&mut self, event: &mut Event, doc: &Doc) {
        if event.default_prevented {
            return;
        }
        if event.is_composing || event.key_code == 229 || event.which == 229 {
            self.composing = true;
        }
        if event.key != "Enter" && event.key != "Escape" {
            return;
        }
        let target = event
            .target
            .clone()
            .or_else(|| doc.active_element.clone());
        if !is_editable(target.as_ref()) {
            return;
        }
        if self.composing {
            Self::stop_command_key(event, false);
            return;
        }
        if self.armed_enter
            && event.key == "Enter"
            && self.now() - self.last_composition_end <= GRACE_MS
        {
            self.clear_armed_enter();
            Self::stop_command_key(event, true);
        }
    }

    pub fn dispatch(
        &mut self,
        doc: &mut Doc,
        win: &mut Win,
        kind: &str,
        mut event: Event,
    ) -> Event {
        if event.target.is_none() {
            event.target = doc.active_element.clone();
        }
        event.default_prevented = false;
        event.stop_immediate = false;
        match kind {
            "compositionstart" => self.on_composition_start(),
            "compositionend" => self.on_composition_end(),
            "keydown" => {
                self.on_key_down_capture(&mut event, doc);
                if !event.stop_immediate && win.command_listener {
                    win.commands += 1;
                }
            }
            _ => {}
        }
        event
    }
}
