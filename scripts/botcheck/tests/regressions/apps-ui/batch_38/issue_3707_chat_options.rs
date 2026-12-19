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
            app_automation_wanted: self.state.app_automation_wanted,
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
        let labelled_by = self.doc.id(title).to_string();
        self.doc.set_attr(panel, "aria-labelledby", &labelled_by);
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
}

#[path = "issue_3707_chat_options/part2.rs"]
mod part2;

#[path = "issue_3707_chat_options/part3.rs"]
mod part3;
