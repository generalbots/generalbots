//! Minimal DOM tree stub for the #3185 tour model (port of 100_tour_app_scope.js).

use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub(super) struct Node {
    pub(super) id: String,
    attrs: BTreeMap<String, String>,
    pub(super) classes: String,
    parent: Option<usize>,
    children: Vec<usize>,
}

#[derive(Clone, Debug)]
pub struct Dom {
    pub(super) nodes: Vec<Node>,
}

impl Dom {
    pub fn new() -> Self {
        let mut dom = Dom { nodes: Vec::new() };
        let html = dom.push("html", "", "");
        let body = dom.push("body", "", "");
        dom.nodes[html].children.push(body);
        dom.nodes[body].parent = Some(html);
        let head = dom.push("head", "", "");
        dom.nodes[html].children.push(head);
        dom.nodes[head].parent = Some(html);

        let chat_window = dom.push("div", "window-chat", "window-focused");
        dom.attach(body, chat_window);
        let chat_body = dom.push("div", "window-body-chat", "");
        dom.attach(chat_window, chat_body);
        let chat_app = dom.push("div", "chat-app", "");
        dom.set_attr(chat_app, "data-gb-app", "chat");
        dom.attach(chat_body, chat_app);
        let chat_messages = dom.push("section", "", "");
        dom.set_attr(chat_messages, "data-tour", "chat.messages");
        dom.attach(chat_app, chat_messages);

        let drive_window = dom.push("div", "window-drive", "");
        dom.attach(body, drive_window);
        let drive_body = dom.push("div", "window-body-drive", "");
        dom.attach(drive_window, drive_body);
        let drive_app = dom.push("div", "drive-app", "");
        dom.set_attr(drive_app, "data-gb-app", "drive");
        dom.attach(drive_body, drive_app);
        let drive_nav = dom.push("aside", "", "");
        dom.set_attr(drive_nav, "data-tour", "drive.nav");
        dom.attach(drive_app, drive_nav);
        let drive_tabs = dom.push("section", "", "");
        dom.set_attr(drive_tabs, "data-tour", "drive.tabs");
        dom.attach(drive_body, drive_tabs);
        dom
    }

    fn push(&mut self, tag: &str, id: &str, classes: &str) -> usize {
        let _ = tag;
        let index = self.nodes.len();
        self.nodes.push(Node {
            id: id.to_string(),
            attrs: BTreeMap::new(),
            classes: classes.to_string(),
            parent: None,
            children: Vec::new(),
        });
        index
    }

    fn attach(&mut self, parent: usize, child: usize) {
        self.nodes[parent].children.push(child);
        self.nodes[child].parent = Some(parent);
    }

    fn set_attr(&mut self, node: usize, name: &str, value: &str) {
        self.nodes[node].attrs.insert(name.to_string(), value.to_string());
    }

    pub fn find_id(&self, id: &str) -> Option<usize> {
        self.nodes.iter().position(|node| node.id == id)
    }

    pub fn find_attr(&self, name: &str, value: &str) -> Option<usize> {
        self.nodes
            .iter()
            .position(|node| node.attrs.get(name).map(String::as_str) == Some(value))
    }

    fn matches(&self, node: usize, selector: &str) -> bool {
        let current = &self.nodes[node];
        if let Some(id) = selector.strip_prefix('#') {
            return current.id == id;
        }
        if let Some(rest) = selector.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            if let Some((name, value)) = rest.split_once('=') {
                let value = value.trim_matches('"');
                return current.attrs.get(name).map(String::as_str) == Some(value);
            }
        }
        if let Some(class) = selector.strip_prefix('.') {
            return current
                .classes
                .split_whitespace()
                .any(|item| item == class);
        }
        false
    }

    pub fn query_selector(&self, start: usize, selector: &str) -> Option<usize> {
        for child in &self.nodes[start].children {
            if self.matches(*child, selector) {
                return Some(*child);
            }
            if let Some(hit) = self.query_selector(*child, selector) {
                return Some(hit);
            }
        }
        None
    }

    pub fn contains(&self, ancestor: usize, mut node: usize) -> bool {
        loop {
            if node == ancestor {
                return true;
            }
            match self.nodes[node].parent {
                Some(parent) => node = parent,
                None => return false,
            }
        }
    }
}
