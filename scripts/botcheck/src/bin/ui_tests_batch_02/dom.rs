use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    None,
    Download { format: String, source: String },
    Copy { source: String },
}

#[derive(Clone, Debug)]
pub struct Element {
    pub tag: String,
    pub id: String,
    pub class: String,
    pub text: String,
    pub title: String,
    pub input_type: String,
    pub attrs: HashMap<String, String>,
    pub dataset: HashMap<String, String>,
    pub style: HashMap<String, String>,
    pub hidden: bool,
    pub connected: bool,
    pub outer_html: String,
    pub children: Vec<usize>,
    pub parent: Option<usize>,
    pub action: Action,
    pub listeners: HashMap<String, Vec<String>>,
}

impl Element {
    fn new(tag: &str) -> Self {
        Self {
            tag: tag.to_uppercase(),
            id: String::new(),
            class: String::new(),
            text: String::new(),
            title: String::new(),
            input_type: String::new(),
            attrs: HashMap::new(),
            dataset: HashMap::new(),
            style: HashMap::new(),
            hidden: false,
            connected: true,
            outer_html: String::new(),
            children: Vec::new(),
            parent: None,
            action: Action::None,
            listeners: HashMap::new(),
        }
    }
}

pub struct Dom {
    pub nodes: Vec<Element>,
    pub roots: Vec<usize>,
}

impl Dom {
    pub fn new() -> Self {
        Self {
            nodes: Vec::new(),
            roots: Vec::new(),
        }
    }

    pub fn create(&mut self, tag: &str) -> usize {
        let id = self.nodes.len();
        self.nodes.push(Element::new(tag));
        self.roots.push(id);
        id
    }

    pub fn create_class(&mut self, tag: &str, class: &str) -> usize {
        let id = self.create(tag);
        self.nodes[id].class = class.to_string();
        id
    }

    pub fn append(&mut self, parent: usize, child: usize) {
        if let Some(old) = self.nodes[child].parent {
            self.nodes[old].children.retain(|item| *item != child);
        }
        self.nodes[child].parent = Some(parent);
        self.nodes[child].connected = true;
        self.nodes[parent].children.push(child);
        self.roots.retain(|item| *item != child);
    }

    pub fn insert_first(&mut self, parent: usize, child: usize) {
        if let Some(old) = self.nodes[child].parent {
            self.nodes[old].children.retain(|item| *item != child);
        }
        self.nodes[child].parent = Some(parent);
        self.nodes[child].connected = true;
        self.nodes[parent].children.insert(0, child);
        self.roots.retain(|item| *item != child);
    }

    pub fn remove(&mut self, id: usize) {
        if let Some(parent) = self.nodes[id].parent.take() {
            self.nodes[parent].children.retain(|item| *item != id);
        }
        self.nodes[id].connected = false;
        self.roots.retain(|item| *item != id);
    }

    pub fn set_text(&mut self, id: usize, text: &str) {
        self.nodes[id].text = text.to_string();
    }

    pub fn text_content(&self, id: usize) -> String {
        let node = &self.nodes[id];
        if node.children.is_empty() {
            return node.text.clone();
        }
        node.children
            .iter()
            .map(|child| self.text_content(*child))
            .collect::<Vec<_>>()
            .join("")
    }

    pub fn set_attr(&mut self, id: usize, name: &str, value: &str) {
        self.nodes[id]
            .attrs
            .insert(name.to_string(), value.to_string());
    }

    pub fn get_attr(&self, id: usize, name: &str) -> String {
        self.nodes[id].attrs.get(name).cloned().unwrap_or_default()
    }

    pub fn has_class(&self, id: usize, class: &str) -> bool {
        self.nodes[id]
            .class
            .split_whitespace()
            .any(|name| name == class)
    }

    pub fn add_class(&mut self, id: usize, class: &str) {
        if class.is_empty() || self.has_class(id, class) {
            return;
        }
        if self.nodes[id].class.is_empty() {
            self.nodes[id].class = class.to_string();
        } else {
            self.nodes[id].class.push(' ');
            self.nodes[id].class.push_str(class);
        }
    }

    pub fn remove_class(&mut self, id: usize, class: &str) {
        let kept = self.nodes[id]
            .class
            .split_whitespace()
            .filter(|name| *name != class)
            .collect::<Vec<_>>()
            .join(" ");
        self.nodes[id].class = kept;
    }

    pub fn toggle_class(&mut self, id: usize, class: &str) -> bool {
        if self.has_class(id, class) {
            self.remove_class(id, class);
            false
        } else {
            self.add_class(id, class);
            true
        }
    }

    pub fn previous_element_sibling(&self, id: usize) -> Option<usize> {
        let parent = self.nodes[id].parent?;
        let children = &self.nodes[parent].children;
        let at = children.iter().position(|item| *item == id)?;
        if at > 0 {
            Some(children[at - 1])
        } else {
            None
        }
    }

    pub fn last_element_child(&self, id: usize) -> Option<usize> {
        self.nodes[id].children.last().copied()
    }

    pub fn query_selector(&self, root: usize, selector: &str) -> Option<usize> {
        self.query_selector_all(root, selector).into_iter().next()
    }

    pub fn query_selector_all(&self, root: usize, selector: &str) -> Vec<usize> {
        let mut found = Vec::new();
        for group in selector.split(',') {
            let group = group.trim();
            if group.is_empty() {
                continue;
            }
            let parts = group.split_whitespace().collect::<Vec<_>>();
            self.collect_selector(root, &parts, &mut found);
        }
        found
    }

    fn collect_selector(&self, root: usize, parts: &[&str], found: &mut Vec<usize>) {
        if parts.is_empty() {
            return;
        }
        let mut current = Vec::new();
        self.collect_descendants(root, parts[0], &mut current);
        if parts.len() == 1 {
            for id in current {
                if !found.contains(&id) {
                    found.push(id);
                }
            }
            return;
        }
        for id in current {
            self.collect_selector(id, &parts[1..], found);
        }
    }

    fn collect_descendants(&self, root: usize, selector: &str, found: &mut Vec<usize>) {
        for child in &self.nodes[root].children {
            if self.matches_simple(*child, selector) {
                found.push(*child);
            }
            self.collect_descendants(*child, selector, found);
        }
    }

    fn matches_simple(&self, id: usize, selector: &str) -> bool {
        let node = &self.nodes[id];
        if let Some(rest) = selector.strip_prefix('#') {
            return node.id == rest;
        }
        if let Some(rest) = selector.strip_prefix('.') {
            return self.has_class(id, rest);
        }
        if let Some(dot) = selector.find('.') {
            let tag = &selector[..dot];
            let class = &selector[dot + 1..];
            return node.tag == tag.to_uppercase() && self.has_class(id, class);
        }
        node.tag == selector.to_uppercase()
    }
}
