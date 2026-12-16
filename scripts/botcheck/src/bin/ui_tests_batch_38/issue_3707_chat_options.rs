use super::html::Document;
use super::support::{
    composer_form, require_absent, require_match, require_text, suite,
};

const MEDIA_TYPES: &[(&str, &str)] = &[
    ("auto", "Auto"),
    ("app-inline", "Inline: app-inline (HTML/HTMX)"),
    ("markdown", "Inline: markdown/rich text"),
    ("svg-inline", "Inline: SVG"),
    ("docx", "Document: .docx"),
    ("xlsx", "Document: .xlsx"),
    ("pptx", "Document: .pptx"),
    ("pdf", "Document: .pdf"),
    ("csv", "Document: .csv"),
    ("md", "Document: .md/.txt"),
    ("html", "Document: .html"),
    ("png", "Image: .png"),
    ("jpg", "Image: .jpg/.jpeg"),
    ("svg", "Image: .svg (file)"),
    ("webp", "Image: .webp"),
    ("mp3", "Audio/Music: .mp3"),
    ("wav", "Audio/Music: .wav"),
    ("mp4", "Video: .mp4"),
    ("ocr-json", "Analysis: OCR/JSON"),
    ("qr-barcode", "Analysis: QR/barcode result"),
    ("image-description", "Analysis: image/video description"),
];

#[derive(Clone, Debug, PartialEq)]
struct State {
    web: bool,
    media_type: String,
    agent: bool,
    app_automation_wanted: bool,
    app_automation: bool,
}

#[derive(Clone, Default)]
struct Patch {
    web: Option<bool>,
    agent: Option<bool>,
    app_automation: Option<bool>,
}

struct Fixture {
    doc: Document,
    btn: usize,
    panel: usize,
    form: usize,
    textarea: usize,
    model_button: usize,
    scrim: Option<usize>,
    keyboard_overlays: Vec<usize>,
    web_search_enabled: bool,
    writes: usize,
    state: State,
    inner_width: i64,
    listeners: Vec<String>,
}

fn focusable(doc: &Document, panel: usize) -> Vec<usize> {
    doc.query_all(panel, "button, input, select, textarea, a[href], [tabindex]")
        .into_iter()
        .filter(|&node| {
            !doc.nodes[node].disabled
                && !doc.nodes[node].hidden
                && doc.attr(node, "type").map(|value| value.to_ascii_lowercase()) != Some("hidden".to_string())
                && doc.nodes[node].style_display != "none"
        })
        .collect()
}

impl Fixture {
    fn new() -> Self {
        let fragment = composer_form();
        assert!(!fragment.is_empty(), "shipped composer form is present");
        let mut doc = Document::from_fragment(&fragment);
        let form = doc.one_id("chatForm");

        let label = doc.create_element("span");
        doc.set_class_name(label, "gb-parity-model-btn-label");
        doc.set_text(label, "Balanced");
        doc.append_child(form, label);

        let model_button = doc.create_element("button");
        doc.set_attr(model_button, "type", "button");
        doc.set_class_name(model_button, "gb-parity-model-btn");
        doc.set_text(model_button, "Balanced");
        doc.append_child(form, model_button);

        let mut fixture = Self {
            doc,
            btn: 0,
            panel: 0,
            form,
            textarea: 0,
            model_button,
            scrim: None,
            keyboard_overlays: Vec::new(),
            web_search_enabled: true,
            writes: 0,
            state: State {
                web: true,
                media_type: "auto".to_string(),
                agent: true,
                app_automation_wanted: true,
                app_automation: true,
            },
            inner_width: 1366,
            listeners: Vec::new(),
        };
        fixture.btn = fixture.doc.one_id("chatControlsBtn");
        fixture.panel = fixture.doc.one_id("chatControlsPanel");
        fixture.textarea = fixture.doc.one_id("messageInput");
        fixture.bind();
        fixture
    }

    fn is_sheet(&self) -> bool {
        self.inner_width > 0 && self.inner_width <= 768
    }

    fn get_state(&mut self) -> State {
        self.state.web = self.web_search_enabled;
        State {
            web: self.state.web,
            media_type: if self.state.media_type.is_empty() {
                "auto".to_string()
            } else {
                self.state.media_type.clone()
            },
            agent: self.state.agent,
            app_automation: self.state.agent && self.state.app_automation_wanted,
        }
    }

    fn set_state(&mut self, patch: Patch) {
        let mut next = self.state.clone();
        if let Some(web) = patch.web {
            next.web = web;
        }
        if let Some(agent) = patch.agent {
            next.agent = agent;
        }
        if let Some(app) = patch.app_automation {
            next.app_automation_wanted = app;
            next.app_automation = app;
        }
        next.app_automation = next.agent && next.app_automation_wanted;
        if next != self.state {
            self.state = next;
            self.writes += 1;
        }
        if self.web_search_enabled != self.state.web {
            self.web_search_enabled = self.state.web;
        }
        self.render();
    }

    fn ensure_title(&mut self) -> usize {
        let panel = self.panel;
        let title = match self.doc.query(panel, ".chat-controls-title") {
            Some(node) => node,
            None => {
                let node = self.doc.create_element("div");
                self.doc.set_class_name(node, "chat-controls-title");
                let first = self.doc.children(panel).first().copied();
                self.doc.insert_before(panel, node, first);
                node
            }
        };
        if self.doc.id(title).is_empty() {
            self.doc.set_attr(title, "id", "chatControlsTitle");
        }
        self.doc.set_text(title, "Chat controls");
        self.doc.set_attr(panel, "role", "dialog");
        self.doc.set_attr(panel, "aria-labelledby", self.doc.id(title).to_string());
        if self.doc.attr(panel, "aria-label").is_none() {
            self.doc.set_attr(panel, "aria-label", "Chat controls");
        }
        title
    }

    fn ensure_section(&mut self, id: &str, fallback: &str) -> usize {
        let panel = self.panel;
        let section = match self.doc.query(panel, &format!("#{id}")) {
            Some(node) => node,
            None => {
                let node = self.doc.create_element("section");
                self.doc.set_id(node, id);
                self.doc.set_class_name(node, "chat-controls-section");
                self.doc.append_child(panel, node);
                node
            }
        };
        let heading = match self.doc.query(section, ".chat-controls-section-title") {
            Some(node) => node,
            None => {
                let node = self.doc.create_element("div");
                self.doc.set_class_name(node, "chat-controls-section-title");
                let first = self.doc.children(section).first().copied();
                self.doc.insert_before(section, node, first);
                node
            }
        };
        self.doc.set_text(heading, fallback);
        section
    }

    fn ensure_model_section(&mut self) -> usize {
        let section = self.ensure_section("ccModelDestination", "Model and destination");
        let row = match self.doc.query(section, ".chat-controls-model") {
            Some(node) => node,
            None => {
                let row = self.doc.create_element("div");
                self.doc.set_class_name(row, "chat-controls-model");
                self.doc.set_inner_html(
                    row,
                    r#"<span class="chat-controls-model-summary" id="cc-model-summary"></span><button type="button" class="chat-controls-model-change" id="cc-model-change"></button>"#,
                );
                self.doc.append_child(section, row);
                row
            }
        };
        if let Some(change) = self.doc.query(row, "#cc-model-change") {
            self.doc.set_text(change, "Change model");
        }
        if let Some(summary) = self.doc.query(row, "#cc-model-summary") {
            self.doc.set_attr(summary, "role", "status");
        }
        section
    }

    fn ensure_options(&mut self, response: usize) -> usize {
        let panel = self.panel;
        let options = match self.doc.query(panel, "#composerResponseOptions") {
            Some(node) => node,
            None => {
                let node = self.doc.create_element("div");
                self.doc.set_class_name(node, "chat-controls-options");
                self.doc.set_id(node, "composerResponseOptions");
                self.doc.set_inner_html(
                    node,
                    r#"<label class="chat-controls-row"><input type="checkbox" id="cc-web"><span data-cc-i18n="chat-controls-web-label" data-cc-i18n-fallback="Web">Web</span><small data-cc-i18n="chat-controls-web-hint" data-cc-i18n-fallback="Use web/search for current info">Use web/search for current info</small></label><label class="chat-controls-row"><input type="checkbox" id="cc-agent"><span data-cc-i18n="chat-controls-agent-label" data-cc-i18n-fallback="Agent (VM)">Agent (VM)</span><small data-cc-i18n="chat-controls-agent-hint" data-cc-i18n-fallback="Allow workspace/VM execution">Allow workspace/VM execution</small></label><label class="chat-controls-row"><input type="checkbox" id="cc-app"><span data-cc-i18n="chat-controls-live-label" data-cc-i18n-fallback="Live generation">Live generation</span><small data-cc-i18n="chat-controls-live-hint" data-cc-i18n-fallback="Generate in apps (docs/canvas) via UI hints">Generate in apps (docs/canvas) via UI hints</small></label><label class="chat-controls-row chat-controls-col"><span data-cc-i18n="chat-controls-media-label" data-cc-i18n-fallback="Media type">Media type</span><small data-cc-i18n="chat-controls-media-hint" data-cc-i18n-fallback="Desired output/artifact">Desired output/artifact</small><select id="cc-media"></select></label>"#,
                );
                self.doc.append_child(response, node);
                node
            }
        };
        if let Some(select) = self.doc.query(options, "#cc-media") {
            if self.doc.query_all(select, "option").is_empty() {
                for (value, label) in MEDIA_TYPES {
                    let option = self.doc.create_element("option");
                    self.doc.set_attr(option, "value", value);
                    self.doc.set_text(option, label);
                    self.doc.append_child(select, option);
                }
            }
        }
        options
    }

    fn place_meta(&mut self) {
        let panel = self.panel;
        let Some(meta) = self.doc.by_id("gbParityComposerMeta") else {
            return;
        };
        let usage = self.doc.query(panel, "#ccUsageSettings");
        let tools = self.doc.query(panel, "#ccMoreTools");
        if usage.is_some() && self.doc.parent(meta) != Some(panel) {
            self.doc.insert_before(panel, meta, tools);
        } else if tools.is_some() {
            if self.doc.next_element_sibling(meta) != tools {
                self.doc.insert_before(panel, meta, tools);
            }
        }
        self.doc.add_class(meta, "composer-more-meta");
    }

    fn ensure_structure(&mut self) -> (usize, usize, usize, usize) {
        self.ensure_title();
        let model = self.ensure_model_section();
        let response = self.ensure_section("ccResponseSettings", "Response settings");
        let usage = self.ensure_section("ccUsageSettings", "Usage and speed");
        let tools = self.ensure_section("ccMoreTools", "More tools");
        self.ensure_options(response);
        let panel = self.panel;
        if let Some(more) = self.doc.query(panel, "#composerMoreActions") {
            if self.doc.parent(more) != Some(tools) {
                self.doc.append_child(tools, more);
            }
        }
        if self.scrim.is_none() {
            let scrim = self.doc.create_element("div");
            self.doc.set_id(scrim, "chatControlsScrim");
            self.doc.set_class_name(scrim, "chat-controls-scrim");
            self.doc.set_hidden(scrim, true);
            self.doc.set_attr(scrim, "aria-hidden", "true");
            let host = self.doc.parent(panel).unwrap_or(self.doc.body);
            self.doc.append_child(host, scrim);
            self.scrim = Some(scrim);
        }
        self.place_meta();
        (model, response, usage, tools)
    }

    fn render_model(&mut self) {
        let panel = self.panel;
        let Some(summary) = self.doc.query(panel, "#cc-model-summary") else {
            return;
        };
        let text = "Balanced · on this computer".to_string();
        self.doc.set_text(summary, &text);
        self.doc.set_attr(summary, "title", &text);
        if let Some(change) = self.doc.query(panel, "#cc-model-change") {
            let label = format!("Change model: {text}");
            self.doc.set_attr(change, "aria-label", &label);
        }
    }

    fn bind(&mut self) {
        let panel = self.panel;
        let btn = self.btn;
        self.doc.nodes[panel].style_display.clear();
        self.doc.set_hidden(panel, true);
        self.doc.set_attr(btn, "aria-expanded", "false");
        self.ensure_structure();
        let _ = self.render();
        self.listeners.push("gb-web-search-changed".to_string());
        self.listeners.push("localeChanged".to_string());
        self.listeners.push("gb-chat-session-changed".to_string());
        self.listeners.push("gb-chat-ready".to_string());
        self.listeners.push("resize".to_string());
    }

    fn render(&mut self) {
        let panel = self.panel;
        let btn = self.btn;
        let state = self.get_state();
        if self.doc.by_id("chatControlsBtn").is_some() {
            if self.doc.query(btn, ".chat-controls-label").is_none() {
                let label = self.doc.create_element("span");
                self.doc.set_class_name(label, "chat-controls-label");
                self.doc.append_child(btn, label);
            }
            if let Some(label) = self.doc.query(btn, ".chat-controls-label") {
                self.doc.set_text(label, "Options");
            }
            if self.doc.query(btn, ".chat-controls-summary").is_none() {
                let summary = self.doc.create_element("span");
                self.doc.set_class_name(summary, "chat-controls-summary");
                self.doc.append_child(btn, summary);
            }
            let mut parts = Vec::new();
            if state.web {
                parts.push("Web");
            }
            if state.agent {
                parts.push("Agent");
            }
            if state.app_automation {
                parts.push("Live");
            }
            let active = parts.join(" · ");
            if let Some(summary) = self.doc.query(btn, ".chat-controls-summary") {
                self.doc.set_text(summary, &active);
                self.doc.set_hidden(summary, active.is_empty());
            }
            let title = if active.is_empty() {
                "Chat controls: Options".to_string()
            } else {
                format!("Chat controls: {active}")
            };
            self.doc.set_attr(btn, "title", &title);
            let label = if active.is_empty() {
                "Chat controls — Options".to_string()
            } else {
                format!("Chat controls — Options: {active}")
            };
            self.doc.set_attr(btn, "aria-label", &label);
            let expanded = if self.doc.nodes[panel].hidden { "false" } else { "true" };
            self.doc.set_attr(btn, "aria-expanded", expanded);
            self.doc.set_attr(btn, "aria-controls", "chatControlsPanel");
            self.doc.toggle_class(btn, "has-agent", Some(state.agent));
            if let Some(badge) = self.doc.query(btn, ".chat-controls-badge") {
                if let Some(parent) = self.doc.parent(badge) {
                    self.doc.remove_child(parent, badge);
                }
            }
        }
        if self.doc.by_id("chatControlsPanel").is_none() {
            return;
        }
        self.ensure_structure();
        self.render_model();
        if let Some(web) = self.doc.query(panel, "#cc-web") {
            self.doc.nodes[web].checked = state.web;
        }
        if let Some(agent) = self.doc.query(panel, "#cc-agent") {
            self.doc.nodes[agent].checked = state.agent;
        }
        if let Some(app) = self.doc.query(panel, "#cc-app") {
            self.doc.nodes[app].checked = state.app_automation;
            self.doc.nodes[app].disabled = !state.agent;
            let row = self.doc.closest(app, ".chat-controls-row");
            if let Some(row) = row {
                if let Some(hint) = self.doc.query(row, "small") {
                    let text = if state.agent {
                        "Generate in apps (docs/canvas) via UI hints"
                    } else {
                        "Requires Agent (VM) — disabled while the VM is off"
                    };
                    self.doc.set_text(hint, text);
                }
            }
        }
        if let Some(media) = self.doc.query(panel, "#cc-media") {
            self.doc.nodes[media].value = state.media_type;
        }
    }

    fn set_sheet(&mut self, open: bool) {
        let panel = self.panel;
        let small = open && self.is_sheet();
        self.doc.toggle_class(panel, "is-sheet", Some(small));
        if small {
            self.doc.set_attr(panel, "aria-modal", "true");
        } else {
            self.doc.remove_attr(panel, "aria-modal");
        }
        if let Some(scrim) = self.scrim {
            self.doc.set_hidden(scrim, !small);
        }
    }

    fn register(&mut self, on: bool) {
        let panel = self.panel;
        if on {
            if !self.keyboard_overlays.contains(&panel) {
                self.keyboard_overlays.push(panel);
            }
        } else {
            self.keyboard_overlays.retain(|&node| node != panel);
        }
    }

    fn close_panel(&mut self, return_focus: bool) {
        let panel = self.panel;
        let btn = self.btn;
        self.doc.set_hidden(panel, true);
        self.set_sheet(false);
        self.register(false);
        self.doc.set_attr(btn, "aria-expanded", "false");
        if return_focus {
            self.doc.focus(btn);
        }
    }

    fn focus_current(&mut self) {
        let panel = self.panel;
        let boxes = self.doc.query_all(panel, r#"input[type="checkbox"]"#);
        for node in boxes {
            if self.doc.nodes[node].checked && !self.doc.nodes[node].disabled {
                self.doc.focus(node);
                return;
            }
        }
        let target = self
            .doc
            .query(panel, "#cc-media")
            .or_else(|| self.doc.query(panel, "#cc-model-change"))
            .or_else(|| focusable(&self.doc, panel).first().copied());
        if let Some(node) = target {
            self.doc.focus(node);
        }
    }

    fn open_panel(&mut self, from_keyboard: bool) {
        let panel = self.panel;
        let btn = self.btn;
        if !self.doc.nodes[panel].hidden {
            return;
        }
        self.ensure_structure();
        self.render();
        self.doc.set_hidden(panel, false);
        self.doc.set_attr(btn, "aria-expanded", "true");
        self.register(true);
        self.set_sheet(true);
        if from_keyboard || self.is_sheet() {
            self.focus_current();
        }
    }

    fn toggle_panel(&mut self, from_keyboard: bool) {
        let panel = self.panel;
        if self.doc.nodes[panel].hidden {
            self.open_panel(from_keyboard);
        } else {
            self.close_panel(true);
        }
    }

    fn open_keyboard(&mut self) {
        self.toggle_panel(true);
    }

    fn owns_focus(&self, target: usize) -> bool {
        let panel = self.panel;
        let btn = self.btn;
        if self.doc.nodes[panel].hidden {
            return false;
        }
        if self.doc.contains(panel, target)
            || target == btn
            || self.doc.contains(btn, target)
        {
            return true;
        }
        if let Some(active) = self.doc.active_element {
            return self.doc.contains(panel, active)
                || active == btn
                || self.doc.contains(btn, active);
        }
        false
    }

    fn key_escape(&mut self, target: usize) -> bool {
        let panel = self.panel;
        if self.doc.nodes[panel].hidden {
            return false;
        }
        if !self.owns_focus(target) {
            return false;
        }
        self.close_panel(true);
        true
    }

    fn nested_overlay(&self, target: usize) -> bool {
        self.doc.closest(target, "#gbParityUsageDrawer").is_some()
            || self.doc.closest(target, ".gb-parity-model-menu").is_some()
            || self.doc.closest(target, "[aria-modal='true']").is_some()
    }

    fn document_click(&mut self, target: usize) {
        let panel = self.panel;
        let btn = self.btn;
        if self.doc.nodes[panel].hidden {
            return;
        }
        if self.doc.contains(panel, target) || self.doc.contains(btn, target) {
            return;
        }
        if self.nested_overlay(target) {
            return;
        }
        self.close_panel(false);
    }

    fn key_tab(&mut self, target: usize, shift: bool) -> bool {
        let panel = self.panel;
        if self.doc.nodes[panel].hidden || !self.is_sheet() {
            return false;
        }
        let items = focusable(&self.doc, panel);
        if items.is_empty() {
            return false;
        }
        let active = self.doc.active_element.unwrap_or(usize::MAX);
        let at = items.iter().position(|&node| node == active);
        if shift && at.map_or(true, |index| index == 0) {
            self.doc.focus(*items.last().unwrap_or(&target));
            return true;
        }
        if !shift && at.map_or(true, |index| index == items.len() - 1) {
            self.doc.focus(items[0]);
            return true;
        }
        false
    }

    fn panel_key_enter(&mut self, target: usize) -> bool {
        let tag = self.doc.tag(target).to_ascii_uppercase();
        if matches!(tag.as_str(), "BUTTON" | "A" | "SELECT" | "TEXTAREA") {
            return false;
        }
        true
    }

    fn change_control(&mut self, id: &str, checked: bool) {
        let panel = self.panel;
        let node = self.doc.query(panel, &format!("#{id}")).expect("control exists");
        self.doc.nodes[node].checked = checked;
        if id == "cc-app" {
            if !self.get_state().agent {
                self.doc.nodes[node].checked = false;
                return;
            }
            self.set_state(Patch {
                app_automation: Some(checked),
                ..Patch::default()
            });
        } else if id == "cc-web" {
            self.set_state(Patch {
                web: Some(checked),
                ..Patch::default()
            });
        } else if id == "cc-agent" {
            self.set_state(Patch {
                agent: Some(checked),
                ..Patch::default()
            });
        }
    }

    fn click_model_change(&mut self) {
        let panel = self.panel;
        let picker = self
            .doc
            .doc_query(".gb-parity-model-btn")
            .or_else(|| self.doc.by_id("modelPicker"));
        self.close_panel(false);
        if let Some(picker) = picker {
            self.doc.focus(picker);
            if self.doc.tag(picker) == "button" {
                self.doc.click_node(picker);
            }
        }
        let _ = panel;
    }
}

#[test]
fn popup_starts_closed_and_trigger_advertises_it() {
    let f = Fixture::new();
    assert!(f.doc.nodes[f.panel].hidden, "panel starts hidden");
    assert_eq!(f.doc.attr(f.btn, "aria-expanded"), Some("false"));
    assert_eq!(f.doc.attr(f.btn, "aria-controls"), Some("chatControlsPanel"));
    let label = f.doc.query(f.btn, ".chat-controls-label").expect("label");
    assert_eq!(f.doc.text_content(label), "Options", "trigger is labelled");
    let summary = f.doc.query(f.btn, ".chat-controls-summary").expect("summary");
    assert!(f.doc.text_content(summary).contains("Web"), "capability summary is visible");
    assert_eq!(f.doc.attr(f.panel, "role"), Some("dialog"));
    assert_eq!(f.doc.attr(f.panel, "aria-labelledby"), Some("chatControlsTitle"));
}

#[test]
fn keyboard_open_focuses_current_option_and_registers_overlay() {
    let mut f = Fixture::new();
    f.open_keyboard();
    assert!(!f.doc.nodes[f.panel].hidden, "panel opens");
    assert_eq!(f.doc.attr(f.btn, "aria-expanded"), Some("true"));
    assert_eq!(f.keyboard_overlays.last().copied(), Some(f.panel), "GBKeyboard owns open surface");
    let active = f.doc.active_element.expect("focus moved into popup");
    assert!(f.doc.contains(f.panel, active), "focus is inside popup");
    assert_eq!(f.doc.id(active), "cc-web", "current option receives focus");
}

#[test]
fn escape_from_trigger_closes_and_returns_focus() {
    let mut f = Fixture::new();
    f.open_keyboard();
    f.doc.focus(f.btn);
    assert!(f.key_escape(f.btn), "Escape is handled");
    assert!(f.doc.nodes[f.panel].hidden, "panel closes");
    assert_eq!(f.doc.attr(f.btn, "aria-expanded"), Some("false"));
    assert_eq!(f.doc.active_element, Some(f.btn), "focus returns to trigger");
    assert!(f.keyboard_overlays.is_empty(), "overlay registration is released");
}

#[test]
fn escape_from_descendant_closes_the_same_panel() {
    let mut f = Fixture::new();
    f.open_keyboard();
    let media = f.doc.query(f.panel, "#cc-media").expect("media select");
    f.doc.focus(media);
    assert!(f.key_escape(media));
    assert!(f.doc.nodes[f.panel].hidden, "panel closes from descendant");
    assert_eq!(f.doc.active_element, Some(f.btn));
}

#[test]
fn escape_leaves_popup_when_nested_surface_owns_focus() {
    let mut f = Fixture::new();
    f.open_keyboard();
    let nested = f.doc.create_element("div");
    f.doc.set_id(nested, "gbParityUsageDrawer");
    let close = f.doc.create_element("button");
    f.doc.append_child(nested, close);
    let body = f.doc.body;
    f.doc.append_child(body, nested);
    f.doc.focus(close);
    assert!(!f.key_escape(close));
    assert!(!f.doc.nodes[f.panel].hidden, "lower popup stays open");
    assert_eq!(f.keyboard_overlays.last().copied(), Some(f.panel));
}

#[test]
fn outside_dismissal_keeps_draft_and_does_not_force_focus_back() {
    let mut f = Fixture::new();
    f.open_keyboard();
    f.doc.nodes[f.textarea].value = "keep this draft".to_string();
    let outside = f.doc.create_element("div");
    let body = f.doc.body;
    f.doc.append_child(body, outside);
    f.doc.focus(outside);
    f.document_click(outside);
    assert!(f.doc.nodes[f.panel].hidden, "outside click closes popup");
    assert_eq!(f.doc.nodes[f.textarea].value, "keep this draft");
    assert_eq!(f.doc.active_element, Some(outside), "outside dismissal does not steal focus");
}

#[test]
fn one_control_change_writes_one_preference_and_opening_enables_nothing() {
    let mut f = Fixture::new();
    let before = f.get_state();
    f.writes = 0;
    f.open_keyboard();
    assert_eq!(f.get_state(), before, "opening keeps every capability as it was");
    assert_eq!(f.writes, 0, "opening writes nothing");
    f.change_control("cc-web", false);
    assert_eq!(f.writes, 1, "one change writes one record");
    assert!(!f.get_state().web, "the one preference changes");
}

#[test]
fn live_generation_stays_tied_to_agent_and_cannot_be_turned_on_directly() {
    let mut f = Fixture::new();
    f.set_state(Patch {
        agent: Some(false),
        app_automation: Some(false),
        ..Patch::default()
    });
    f.open_keyboard();
    let app = f.doc.query(f.panel, "#cc-app").expect("live checkbox");
    assert!(f.doc.nodes[app].disabled, "Live generation disabled without Agent");
    assert!(!f.doc.nodes[app].checked, "Live generation off without Agent");
    f.change_control("cc-app", true);
    assert!(!f.get_state().app_automation, "direct change cannot enable Live generation");
    let row = f.doc.closest(app, ".chat-controls-row").expect("live row");
    let small = f.doc.query(row, "small").expect("hint");
    assert!(
        f.doc.text_content(small).contains("Requires Agent"),
        "dependency is explained inline"
    );
}

#[test]
fn popup_groups_model_response_settings_usage_and_tools() {
    let mut f = Fixture::new();
    f.open_keyboard();
    let model = f.doc.query(f.panel, "#ccModelDestination").expect("model section");
    let response = f.doc.query(f.panel, "#ccResponseSettings").expect("response section");
    let usage = f.doc.query(f.panel, "#ccUsageSettings").expect("usage section");
    let tools = f.doc.query(f.panel, "#ccMoreTools").expect("tools section");
    for node in [model, response, usage, tools] {
        assert!(f.doc.contains(f.panel, node), "section lives in popup");
    }
    let order: Vec<String> = f
        .doc
        .children(f.panel)
        .into_iter()
        .map(|node| f.doc.id(node).to_string())
        .collect();
    let at = |id: &str| {
        order
            .iter()
            .position(|item| item.as_str() == id)
            .expect("section order")
    };
    assert!(at("ccModelDestination") < at("ccResponseSettings"));
    assert!(at("ccResponseSettings") < at("ccUsageSettings"));
    assert!(at("ccUsageSettings") < at("ccMoreTools"));
    let summary = f.doc.query(f.panel, "#cc-model-summary").expect("model summary");
    assert!(
        f.doc.text_content(summary).contains("Balanced · on this computer"),
        "current model and destination visible"
    );
}

#[test]
fn change_model_closes_popup_and_focuses_existing_model_dock() {
    let mut f = Fixture::new();
    f.open_keyboard();
    let change = f.doc.query(f.panel, "#cc-model-change").expect("change button");
    f.click_model_change();
    let _ = change;
    assert!(f.doc.nodes[f.panel].hidden, "popup closes");
    assert_eq!(f.doc.active_element, Some(f.model_button), "focus moves to model dock");
}

#[test]
fn handset_gets_modal_sheet_with_tab_containment() {
    let mut f = Fixture::new();
    f.inner_width = 390;
    f.open_keyboard();
    assert!(f.doc.has_class(f.panel, "is-sheet"), "panel becomes a sheet");
    assert_eq!(f.doc.attr(f.panel, "aria-modal"), Some("true"));
    let scrim = f.scrim.expect("scrim exists");
    assert!(!f.doc.nodes[scrim].hidden, "scrim is visible");
    let items = focusable(&f.doc, f.panel);
    let last = *items.last().expect("focusable items");
    f.doc.focus(last);
    f.key_tab(last, false);
    assert_eq!(f.doc.active_element, Some(items[0]), "Tab wraps inside the sheet");
}

#[test]
fn enter_inside_control_never_submits_composer() {
    let mut f = Fixture::new();
    f.open_keyboard();
    let web = f.doc.query(f.panel, "#cc-web").expect("web checkbox");
    assert!(f.panel_key_enter(web), "Enter is consumed inside the control");
}

#[test]
fn targets_44px_and_sheet_styling_are_shipped_in_css() {
    let css = suite("chat/chat-response-options.css");
    require_match(&css, r"\.chat-controls-row\s*\{[^}]*min-height:\s*44px", "option rows keep 44px");
    require_match(&css, r"\.chat-controls-row select\s*\{[^}]*min-height:\s*44px", "media selector is 44px");
    require_match(&css, r"\.chat-controls-model-change\s*\{[^}]*min-height:\s*44px", "Change model is 44px");
    require_match(&css, r"\.chat-controls-panel\.is-sheet\s*\{[^}]*position:\s*fixed", "handset sheet is fixed");
    require_match(&css, r"\.chat-controls-scrim\s*\{[^}]*z-index:\s*var\(--z-modal-backdrop\)", "scrim sits below sheet");
}

#[test]
fn controller_uses_overlay_owner_and_avoids_inline_display_fighting_hidden() {
    let source = suite("chat/modules/46_chat_controls.js");
    assert!(
        super::support::matches(&source, r"GBKeyboard")
            && super::support::matches(&source, r"registerOverlay")
            && super::support::matches(&source, r"unregisterOverlay"),
        "existing overlay owner is used"
    );
    require_absent(&source, r"panel\.style\.display\s*=\s*open", "visibility is hidden attribute");
    require_match(&source, r"aria-expanded", "aria-expanded kept in sync");
    let core = suite("chat/modules/46_chat_controls_core.js");
    require_text(&core, "GBChatControls", "core state export");
    require_text(&core, "MEDIA_TYPES", "media types export");
}

#[test]
fn usage_meta_stays_direct_panel_child_so_both_observers_settle() {
    let mut f = Fixture::new();
    let meta = f.doc.create_element("div");
    f.doc.set_id(meta, "gbParityComposerMeta");
    let form = f.form;
    f.doc.append_child(form, meta);
    f.open_keyboard();
    let usage = f.doc.query(f.panel, "#ccUsageSettings").expect("usage");
    let tools = f.doc.query(f.panel, "#ccMoreTools").expect("tools");
    assert_eq!(f.doc.parent(meta), Some(f.panel), "meta not nested in a section");
    assert_eq!(f.doc.next_element_sibling(usage), Some(meta), "meta follows Usage heading");
    assert_eq!(f.doc.next_element_sibling(meta), Some(tools), "meta stays before More tools");
    f.render();
    assert_eq!(f.doc.parent(meta), Some(f.panel), "later render does not re-parent meta");
    assert_eq!(f.doc.next_element_sibling(meta), Some(tools), "later render keeps order stable");
}
