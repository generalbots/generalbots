use std::collections::BTreeMap;

pub type NodeId = usize;

const STYLE_CSS: &str = concat!(
    ".mail-insert-layer{position:fixed;inset:0;z-index:var(--z-overlay);display:flex;align-items:center;justify-content:center;padding:var(--id-space-4);",
    "background:color-mix(in srgb,var(--id-ink) 38%,transparent);overscroll-behavior:contain;}",
    ".mail-insert-card{box-sizing:border-box;inline-size:min(440px,100%);max-block-size:calc(100vh - 32px);overflow:auto;display:flex;flex-direction:column;gap:var(--id-space-3);padding:var(--id-space-5);}",
    ".mail-insert-field :is(input){box-sizing:border-box;inline-size:100%;min-block-size:44px;padding:0 var(--id-space-2);border:1px solid var(--id-line);border-radius:var(--id-radius-control);font:inherit;}",
    ".mail-insert-actions button{box-sizing:border-box;min-block-size:44px;min-inline-size:44px;padding:0 var(--id-space-4);border:1px solid var(--id-line);border-radius:var(--id-radius-control);font:inherit;font-weight:600;cursor:pointer;}",
    "@media (max-width:520px){.mail-insert-actions{flex-direction:column-reverse;}.mail-insert-actions button{inline-size:100%;}}"
);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl Rect {
    pub fn new(left: f64, top: f64, right: f64, bottom: f64) -> Self {
        Self { left, top, right, bottom }
    }

    pub fn center(&self) -> (f64, f64) {
        ((self.left + self.right) / 2.0, (self.top + self.bottom) / 2.0)
    }

    pub fn overlaps(&self, other: &Rect) -> bool {
        self.left <= other.right
            && self.right >= other.left
            && self.top <= other.bottom
            && self.bottom >= other.top
    }

    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.left && x <= self.right && y >= self.top && y <= self.bottom
    }
}

#[derive(Clone, Debug, Default)]
pub struct Node {
    pub tag: String,
    pub id: String,
    pub class: String,
    pub name: String,
    pub value: String,
    pub input_type: String,
    pub required: bool,
    pub hidden: bool,
    pub text: String,
    pub attrs: BTreeMap<String, String>,
    pub children: Vec<NodeId>,
    pub parent: Option<NodeId>,
    pub listeners: BTreeMap<String, usize>,
    pub rect: Option<Rect>,
    pub style_max_width: String,
    pub z: f64,
    pub focus_count: usize,
    pub focus_denied: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyOutcome {
    pub default_prevented: bool,
    pub stopped: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CancelOutcome {
    pub default_prevented: bool,
    pub stopped: bool,
}

#[derive(Clone, Debug)]
pub struct World {
    pub nodes: Vec<Node>,
    pub body: NodeId,
    pub head: NodeId,
    pub modal: NodeId,
    pub compose_body: NodeId,
    pub active: Option<NodeId>,
    pub layer: Option<NodeId>,
    pub last_layer: Option<NodeId>,
    pub active_kind: Option<String>,
    pub url: Option<NodeId>,
    pub text: Option<NodeId>,
    pub error: Option<NodeId>,
    pub cancel: Option<NodeId>,
    pub confirm: Option<NodeId>,
    pub native_prompt: usize,
    pub gb_prompt: usize,
    pub modal_close: usize,
    pub modal_cancel_bound: bool,
    pub selection_text: String,
    pub selection_collapsed: bool,
    pub width: f64,
    pub height: f64,
}

impl World {
    pub fn new(width: f64, height: f64, selected_text: &str) -> Self {
        let mut world = World {
            nodes: Vec::new(),
            body: 0,
            head: 0,
            modal: 0,
            compose_body: 0,
            active: None,
            layer: None,
            last_layer: None,
            active_kind: None,
            url: None,
            text: None,
            error: None,
            cancel: None,
            confirm: None,
            native_prompt: 0,
            gb_prompt: 0,
            modal_close: 0,
            modal_cancel_bound: false,
            selection_text: selected_text.to_string(),
            selection_collapsed: selected_text.is_empty(),
            width,
            height,
        };
        world.body = world.new_node("body");
        world.head = world.new_node("head");
        let modal = world.new_node("dialog");
        world.set_attr(modal, "id", "compose-modal");
        world.modal = modal;
        let modal_rect = world.modal_rect();
        world.nodes[modal].rect = Some(modal_rect);
        world.append_child(world.body, modal);
        let content = world.new_node("div");
        world.set_attr(content, "class", "modal-content");
        world.append_child(modal, content);
        let compose_body = world.new_node("div");
        world.set_attr(compose_body, "id", "compose-body");
        world.set_attr(compose_body, "class", "compose-body");
        world.set_attr(compose_body, "contenteditable", "true");
        world.nodes[compose_body].name = "body-editor".to_string();
        let compose_rect = world.compose_rect();
        world.nodes[compose_body].rect = Some(compose_rect);
        world.compose_body = compose_body;
        world.append_child(content, compose_body);
        world.focus(compose_body);
        world
    }

    pub fn make(width: f64, height: f64, kind: &str) -> Self {
        let mut world = Self::new(width, height, "");
        world.open(kind);
        world
    }

    fn modal_rect(&self) -> Rect {
        let dialog_height = 640.0_f64.min(self.height - 16.0);
        let top = (self.height - dialog_height) / 2.0;
        Rect::new(8.0, top, self.width - 8.0, top + dialog_height)
    }

    fn compose_rect(&self) -> Rect {
        let modal = self.modal_rect();
        Rect::new(modal.left + 12.0, modal.top + 150.0, modal.right - 12.0, modal.bottom - 60.0)
    }

    pub(crate) fn new_node(&mut self, tag: &str) -> NodeId {
        self.nodes.push(Node {
            tag: tag.to_ascii_uppercase(),
            ..Node::default()
        });
        self.nodes.len() - 1
    }

    pub fn set_attr(&mut self, id: NodeId, key: &str, value: &str) {
        let node = &mut self.nodes[id];
        node.attrs.insert(key.to_string(), value.to_string());
        match key {
            "id" => node.id = value.to_string(),
            "class" => node.class = value.to_string(),
            _ => {}
        }
    }

    pub fn get_attr(&self, id: NodeId, key: &str) -> Option<&str> {
        self.nodes[id].attrs.get(key).map(String::as_str)
    }

    pub fn append_child(&mut self, parent: NodeId, child: NodeId) {
        if let Some(old) = self.nodes[child].parent {
            self.nodes[old].children.retain(|item| *item != child);
        }
        self.nodes[child].parent = Some(parent);
        self.nodes[parent].children.push(child);
    }

    pub fn remove_from_parent(&mut self, child: NodeId) {
        if let Some(parent) = self.nodes[child].parent.take() {
            self.nodes[parent].children.retain(|item| *item != child);
        }
    }

    pub fn contains(&self, ancestor: NodeId, node: NodeId) -> bool {
        if ancestor == node {
            return true;
        }
        let mut current = self.nodes[node].parent;
        while let Some(id) = current {
            if id == ancestor {
                return true;
            }
            current = self.nodes[id].parent;
        }
        false
    }

    pub fn focus(&mut self, node: NodeId) {
        if !self.contains(self.modal, node) {
            self.nodes[node].focus_denied += 1;
            return;
        }
        self.nodes[node].focus_count += 1;
        self.active = Some(node);
    }

    pub fn get_id(&self, id: &str) -> Option<NodeId> {
        (0..self.nodes.len())
            .rev()
            .find(|index| self.nodes[*index].id == id)
    }

    pub(crate) fn ensure_style(&mut self) {
        if self.get_id("mail-insert-dialog-style").is_some() {
            return;
        }
        let style = self.new_node("style");
        self.set_attr(style, "id", "mail-insert-dialog-style");
        self.nodes[style].text = STYLE_CSS.to_string();
        self.append_child(self.head, style);
    }

    pub(crate) fn create_field(&mut self, label_text: &str, input: NodeId) -> NodeId {
        let wrap = self.new_node("div");
        self.set_attr(wrap, "class", "mail-insert-field");
        let label = self.new_node("label");
        let for_id = self.nodes[input].id.clone();
        self.set_attr(label, "for", &for_id);
        self.nodes[label].text = label_text.to_string();
        self.append_child(wrap, label);
        self.append_child(wrap, input);
        wrap
    }

    pub(crate) fn create_input(&mut self, id: &str, input_type: &str) -> NodeId {
        let input = self.new_node("input");
        self.set_attr(input, "id", id);
        self.nodes[input].input_type = input_type.to_string();
        self.set_attr(input, "autocomplete", if input_type == "url" { "url" } else { "off" });
        self.set_attr(input, "spellcheck", "false");
        input
    }

    pub(crate) fn layout(
        &mut self,
        layer: NodeId,
        form: NodeId,
        url: NodeId,
        text: NodeId,
        confirm: NodeId,
        cancel: NodeId,
    ) {
        let width = self.width;
        let height = self.height;
        self.nodes[layer].rect = Some(Rect::new(0.0, 0.0, width, height));
        self.nodes[layer].z = 1600.0;
        let pad = 16.0;
        let card_width = 440.0_f64.min(width - pad * 2.0);
        let card_height = 368.0;
        let left = (width - card_width) / 2.0;
        let top = (height - card_height) / 2.0;
        let right = left + card_width;
        let bottom = top + card_height;
        self.nodes[form].rect = Some(Rect::new(left, top, right, bottom));
        self.nodes[url].rect = Some(Rect::new(left + 24.0, top + 80.0, right - 24.0, top + 124.0));
        self.nodes[text].rect = Some(Rect::new(left + 24.0, top + 160.0, right - 24.0, top + 204.0));
        self.nodes[confirm].rect = Some(Rect::new(left + 24.0, top + 248.0, right - 24.0, top + 292.0));
        self.nodes[cancel].rect = Some(Rect::new(left + 24.0, top + 300.0, right - 24.0, top + 344.0));
    }

    pub fn layer_id(&self) -> Option<NodeId> {
        let layer = self.layer?;
        if self.contains(self.modal, layer) {
            Some(layer)
        } else {
            None
        }
    }

    pub fn layer_count(&self) -> usize {
        self.nodes[self.modal]
            .children
            .iter()
            .filter(|child| has_class(&self.nodes[**child].class, "mail-insert-layer"))
            .count()
    }

    pub fn form(&self) -> Option<NodeId> {
        let layer = self.layer_id()?;
        self.by_class(layer, "mail-insert-card")
    }

    pub fn by_class(&self, root: NodeId, name: &str) -> Option<NodeId> {
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            if has_class(&self.nodes[id].class, name) {
                return Some(id);
            }
            for child in self.nodes[id].children.iter().rev() {
                stack.push(*child);
            }
        }
        None
    }

    pub fn descendant(&self, root: NodeId, predicate: &dyn Fn(&Node) -> bool) -> Option<NodeId> {
        let mut stack = self.nodes[root].children.clone();
        stack.reverse();
        while let Some(id) = stack.pop() {
            if predicate(&self.nodes[id]) {
                return Some(id);
            }
            for child in self.nodes[id].children.iter().rev() {
                stack.push(*child);
            }
        }
        None
    }

    pub fn label_for(&self, input_id: &str) -> Option<String> {
        let form = self.form()?;
        for field in &self.nodes[form].children {
            if !has_class(&self.nodes[*field].class, "mail-insert-field") {
                continue;
            }
            let input = self.descendant(*field, &|node| node.id == input_id);
            if input.is_none() {
                continue;
            }
            let label = self.descendant(*field, &|node| node.tag == "LABEL");
            return label.map(|id| self.nodes[id].text.clone());
        }
        None
    }

    pub fn css(&self) -> String {
        self.get_id("mail-insert-dialog-style")
            .map(|id| self.nodes[id].text.clone())
            .unwrap_or_default()
    }
}

pub fn has_class(class_name: &str, name: &str) -> bool {
    format!(" {class_name} ").contains(&format!(" {name} "))
}
