//! Port of botui/ui/suite/tests/chat-conv-stub-dom.js (shared fixture, no JS assertions).
//! The Rust port covers the DOM, selector, fetch-queue and timer contracts. The
//! `vm.runInContext` script loader is intentionally a gap (no JS engine here).
#![cfg(test)]

use regex::Regex;
use serde_json::{json, Value};
use std::collections::{BTreeMap, VecDeque};

#[derive(Clone, Debug)]
pub struct Element {
    pub tag_name: String,
    pub id: String,
    pub class_name: String,
    pub style: BTreeMap<String, String>,
    pub dataset: BTreeMap<String, String>,
    pub value: String,
    pub disabled: bool,
    pub scroll_top: f64,
    pub client_height: f64,
    pub scroll_height: f64,
    pub children: Vec<usize>,
    pub parent_node: Option<usize>,
    pub text: String,
    pub html: String,
    pub attrs: BTreeMap<String, String>,
    pub listeners: BTreeMap<String, usize>,
}

impl Element {
    fn new(tag: &str) -> Self {
        Self {
            tag_name: if tag.is_empty() { "DIV".to_string() } else { tag.to_uppercase() },
            id: String::new(),
            class_name: String::new(),
            style: BTreeMap::new(),
            dataset: BTreeMap::new(),
            value: String::new(),
            disabled: false,
            scroll_top: 0.0,
            client_height: 240.0,
            scroll_height: 240.0,
            children: Vec::new(),
            parent_node: None,
            text: String::new(),
            html: String::new(),
            attrs: BTreeMap::new(),
            listeners: BTreeMap::new(),
        }
    }

    pub fn class_contains(&self, name: &str) -> bool {
        self.class_name.split_whitespace().any(|part| part == name)
    }
}

#[derive(Clone, Debug)]
pub struct Document {
    pub nodes: Vec<Element>,
    pub body: usize,
    pub html: usize,
    pub ready_state: String,
    pub listeners: BTreeMap<String, usize>,
}

impl Document {
    pub fn new() -> Self {
        let mut doc = Self {
            nodes: Vec::new(),
            body: 0,
            html: 0,
            ready_state: "complete".to_string(),
            listeners: BTreeMap::new(),
        };
        doc.body = doc.create_element("body");
        doc.html = doc.create_element("html");
        doc
    }

    pub fn create_element(&mut self, tag: &str) -> usize {
        let index = self.nodes.len();
        self.nodes.push(Element::new(tag));
        index
    }

    pub fn append_child(&mut self, parent: usize, child: usize) -> usize {
        if let Some(c) = self.nodes.get_mut(child) {
            c.parent_node = Some(parent);
        }
        if let Some(p) = self.nodes.get_mut(parent) {
            p.children.push(child);
        }
        child
    }

    pub fn insert_before(&mut self, parent: usize, child: usize, reference: Option<usize>) -> usize {
        let reference = match reference {
            Some(r) => r,
            None => return self.append_child(parent, child),
        };
        if let Some(c) = self.nodes.get_mut(child) {
            c.parent_node = Some(parent);
        }
        if let Some(p) = self.nodes.get_mut(parent) {
            match p.children.iter().position(|c| *c == reference) {
                Some(at) => p.children.insert(at, child),
                None => p.children.push(child),
            }
        }
        child
    }

    pub fn remove_child(&mut self, parent: usize, child: usize) {
        if let Some(p) = self.nodes.get_mut(parent) {
            p.children.retain(|c| *c != child);
        }
        if let Some(c) = self.nodes.get_mut(child) {
            c.parent_node = None;
        }
    }

    pub fn class_add(&mut self, node: usize, class: &str) {
        if let Some(n) = self.nodes.get_mut(node) {
            if !n.class_contains(class) {
                n.class_name = format!("{} {}", n.class_name, class).trim().to_string();
            }
        }
    }

    pub fn class_remove(&mut self, node: usize, class: &str) {
        if let Some(n) = self.nodes.get_mut(node) {
            n.class_name = n
                .class_name
                .split_whitespace()
                .filter(|part| *part != class)
                .collect::<Vec<_>>()
                .join(" ");
        }
    }

    pub fn class_toggle(&mut self, node: usize, class: &str, want: Option<bool>) -> bool {
        let has = self.nodes.get(node).map_or(false, |n| n.class_contains(class));
        let want = want.unwrap_or(!has);
        if want && !has {
            self.class_add(node, class);
        }
        if !want && has {
            self.class_remove(node, class);
        }
        want
    }

    pub fn set_attribute(&mut self, node: usize, name: &str, value: &str) {
        if let Some(n) = self.nodes.get_mut(node) {
            if name == "id" {
                n.id = value.to_string();
            }
            n.attrs.insert(name.to_string(), value.to_string());
        }
    }

    pub fn get_attribute(&self, node: usize, name: &str) -> Option<&str> {
        self.nodes.get(node).and_then(|n| n.attrs.get(name)).map(String::as_str)
    }

    pub fn add_event_listener(&mut self, node: usize, kind: &str) {
        if let Some(n) = self.nodes.get_mut(node) {
            *n.listeners.entry(kind.to_string()).or_insert(0) += 1;
        }
    }

    pub fn dispatch_event(&self, node: usize, kind: &str) -> bool {
        self.nodes
            .get(node)
            .map_or(false, |n| n.listeners.get(kind).copied().unwrap_or(0) > 0)
    }

    pub fn text_content(&self, node: usize) -> String {
        fn collect(doc: &Document, node: usize) -> String {
            match doc.nodes.get(node) {
                Some(n) => {
                    let mut out = n.text.clone();
                    for child in &n.children {
                        out.push_str(&collect(doc, *child));
                    }
                    out
                }
                None => String::new(),
            }
        }
        collect(self, node)
    }

    pub fn set_text_content(&mut self, node: usize, value: &str) {
        let children = match self.nodes.get_mut(node) {
            Some(n) => {
                n.text = value.to_string();
                std::mem::take(&mut n.children)
            }
            None => return,
        };
        for child in children {
            if let Some(c) = self.nodes.get_mut(child) {
                c.parent_node = None;
            }
        }
    }

    pub fn set_inner_html(&mut self, node: usize, value: &str) {
        let children = match self.nodes.get_mut(node) {
            Some(n) => {
                n.html = value.to_string();
                std::mem::take(&mut n.children)
            }
            None => return,
        };
        for child in children {
            if let Some(c) = self.nodes.get_mut(child) {
                c.parent_node = None;
            }
        }
    }

    pub fn first_element_child(&self, node: usize) -> Option<usize> {
        self.nodes.get(node).and_then(|n| n.children.first().copied())
    }

    pub fn next_sibling(&self, node: usize) -> Option<usize> {
        let n = self.nodes.get(node)?;
        let parent = self.nodes.get(n.parent_node?)?;
        let at = parent.children.iter().position(|c| *c == node)?;
        parent.children.get(at + 1).copied()
    }

    pub fn is_connected(&self, node: usize) -> bool {
        let mut cursor = Some(node);
        while let Some(current) = cursor {
            if current == self.body {
                return true;
            }
            cursor = self.nodes.get(current).and_then(|n| n.parent_node);
        }
        false
    }

    pub fn descendants(&self, root: usize) -> Vec<usize> {
        fn walk(doc: &Document, node: usize, out: &mut Vec<usize>) {
            if let Some(n) = doc.nodes.get(node) {
                for child in &n.children {
                    out.push(*child);
                    walk(doc, *child, out);
                }
            }
        }
        let mut out = Vec::new();
        walk(self, root, &mut out);
        out
    }

    pub fn match_sel(&self, node: usize, selector: &str) -> bool {
        let el = match self.nodes.get(node) {
            Some(el) => el,
            None => return false,
        };
        let token_re = match Regex::new(r"[.#]?[A-Za-z0-9_-]+") {
            Ok(re) => re,
            Err(_) => return false,
        };
        let tokens: Vec<&str> = token_re.find_iter(selector).map(|m| m.as_str()).collect();
        if tokens.is_empty() {
            return false;
        }
        tokens.iter().all(|tok| {
            if let Some(rest) = tok.strip_prefix('#') {
                el.id == rest
            } else if let Some(rest) = tok.strip_prefix('.') {
                el.class_contains(rest)
            } else {
                el.tag_name == tok.to_uppercase()
            }
        })
    }

    pub fn query_selector_all(&self, root: usize, selector: &str) -> Vec<usize> {
        self.descendants(root)
            .into_iter()
            .filter(|node| self.match_sel(*node, selector))
            .collect()
    }

    pub fn query_selector(&self, root: usize, selector: &str) -> Option<usize> {
        self.query_selector_all(root, selector).into_iter().next()
    }

    pub fn get_element_by_id(&self, id: &str) -> Option<usize> {
        self.descendants(self.body)
            .into_iter()
            .find(|node| self.nodes.get(*node).map_or(false, |n| n.id == id))
    }
}

#[derive(Clone, Debug)]
pub enum Reply {
    Empty,
    Json(Value),
    Throw(String),
}

#[derive(Clone, Debug)]
pub struct Timer {
    pub id: u64,
    pub delay_ms: u64,
}

#[derive(Clone, Debug)]
pub struct Env {
    pub document: Document,
    pub requests: Vec<String>,
    pub replies: VecDeque<Reply>,
    pub fire_events: Vec<String>,
    pub timers: Vec<Timer>,
    pub next_timer: u64,
    pub localStorage: BTreeMap<String, String>,
    pub sessionStorage: BTreeMap<String, String>,
    pub token: String,
    pub active_bot: String,
    pub location_href: String,
}

impl Env {
    pub fn new(document: Document) -> Self {
        Self {
            document,
            requests: Vec::new(),
            replies: VecDeque::new(),
            fire_events: Vec::new(),
            timers: Vec::new(),
            next_timer: 1,
            localStorage: BTreeMap::new(),
            sessionStorage: BTreeMap::new(),
            token: "harness-token".to_string(),
            active_bot: "default".to_string(),
            location_href: "http://localhost:3000/default".to_string(),
        }
    }

    pub fn reply(&mut self, reply: Reply) {
        self.replies.push_back(reply);
    }

    pub fn fetch(&mut self, url: &str) -> Result<Value, String> {
        self.requests.push(url.to_string());
        match self.replies.pop_front() {
            None | Some(Reply::Empty) => Ok(json!({ "sessions": [] })),
            Some(Reply::Json(value)) => Ok(value),
            Some(Reply::Throw(message)) => Err(message),
        }
    }

    pub fn fire(&mut self, event_type: &str, detail: Value) {
        self.fire_events.push(format!("{event_type}:{}", detail));
    }

    pub fn set_timeout(&mut self, delay_ms: u64) -> u64 {
        let id = self.next_timer;
        self.next_timer += 1;
        self.timers.push(Timer { id, delay_ms });
        id
    }

    pub fn clear_timeout(&mut self, id: u64) {
        self.timers.retain(|timer| timer.id != id);
    }

    pub fn flush(&mut self) -> usize {
        let mut ran = 0;
        while !self.timers.is_empty() && ran < 50 {
            self.timers.remove(0);
            ran += 1;
        }
        ran
    }

    pub fn gbt(&self, key: &str, fallback: Option<&str>, params: &BTreeMap<String, String>) -> String {
        let template = fallback.unwrap_or(key);
        let re = match Regex::new(r"\{(\w+)\}") {
            Ok(re) => re,
            Err(_) => return template.to_string(),
        };
        re.replace_all(template, |caps: &regex::Captures| {
            let name = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            params.get(name).cloned().unwrap_or_else(|| caps[0].to_string())
        })
        .to_string()
    }

    pub fn format_date(&self, iso_date: &str) -> String {
        iso_date.chars().take(10).collect()
    }

    pub fn dispatch_window_event(&mut self, event_type: &str, detail: Value) -> bool {
        self.fire(event_type, detail);
        true
    }
}


#[cfg(test)]
#[path = "chat_conv_dom_tests.rs"]
mod tests;
