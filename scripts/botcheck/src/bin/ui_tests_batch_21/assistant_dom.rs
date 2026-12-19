//! Port of botui/ui/suite/tests/assistant-drive-stub-dom.js (shared fixture, no JS assertions).
#![cfg(test)]

use regex::Regex;
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct Node {
    pub tag_name: String,
    pub class_name: String,
    pub id: String,
    pub hidden: bool,
    pub disabled: bool,
    pub tab_index: i64,
    pub style: BTreeMap<String, String>,
    pub attributes: BTreeMap<String, String>,
    pub listener_types: Vec<String>,
    pub child_nodes: Vec<usize>,
    pub parent_node: Option<usize>,
    pub owner_document: Option<usize>,
    pub value: String,
    pub text_content: String,
    pub html: String,
}

impl Node {
    fn new(tag: &str) -> Self {
        Self {
            tag_name: if tag.is_empty() { "DIV".to_string() } else { tag.to_uppercase() },
            class_name: String::new(),
            id: String::new(),
            hidden: false,
            disabled: false,
            tab_index: 0,
            style: BTreeMap::new(),
            attributes: BTreeMap::new(),
            listener_types: Vec::new(),
            child_nodes: Vec::new(),
            parent_node: None,
            owner_document: None,
            value: String::new(),
            text_content: String::new(),
            html: String::new(),
        }
    }

    pub fn class_list_contains(&self, name: &str) -> bool {
        self.class_name.split_whitespace().any(|part| part == name)
    }
}

#[derive(Clone, Debug)]
pub struct Document {
    pub nodes: Vec<Node>,
    pub body: usize,
    pub head: usize,
    pub active_element: Option<usize>,
    pub ready_state: String,
    pub listeners: BTreeMap<String, usize>,
}

impl Document {
    pub fn new() -> Self {
        let mut doc = Self {
            nodes: Vec::new(),
            body: 0,
            head: 0,
            active_element: None,
            ready_state: "complete".to_string(),
            listeners: BTreeMap::new(),
        };
        let body = doc.create_element("body");
        let head = doc.create_element("head");
        doc.body = body;
        doc.head = head;
        doc
    }

    pub fn create_element(&mut self, tag: &str) -> usize {
        let index = self.nodes.len();
        let mut node = Node::new(tag);
        node.owner_document = Some(0);
        self.nodes.push(node);
        index
    }

    pub fn append_child(&mut self, parent: usize, child: usize) -> usize {
        let owner = self.nodes.get(parent).and_then(|p| p.owner_document);
        if let Some(n) = self.nodes.get_mut(child) {
            n.parent_node = Some(parent);
            if n.owner_document.is_none() {
                n.owner_document = owner;
            }
        }
        if let Some(p) = self.nodes.get_mut(parent) {
            p.child_nodes.push(child);
        }
        child
    }

    pub fn remove(&mut self, node: usize) {
        let parent = match self.nodes.get(node).and_then(|n| n.parent_node) {
            Some(p) => p,
            None => return,
        };
        if let Some(p) = self.nodes.get_mut(parent) {
            p.child_nodes.retain(|c| *c != node);
        }
        if let Some(n) = self.nodes.get_mut(node) {
            n.parent_node = None;
        }
    }

    pub fn set_attribute(&mut self, node: usize, name: &str, value: &str) {
        if let Some(n) = self.nodes.get_mut(node) {
            n.attributes.insert(name.to_string(), value.to_string());
        }
    }

    pub fn get_attribute(&self, node: usize, name: &str) -> Option<&str> {
        self.nodes
            .get(node)
            .and_then(|n| n.attributes.get(name))
            .map(String::as_str)
    }

    pub fn has_attribute(&self, node: usize, name: &str) -> bool {
        self.nodes
            .get(node)
            .map_or(false, |n| n.attributes.contains_key(name))
    }

    pub fn add_event_listener(&mut self, node: usize, kind: &str) {
        if let Some(n) = self.nodes.get_mut(node) {
            if !n.listener_types.iter().any(|k| k == kind) {
                n.listener_types.push(kind.to_string());
            }
        }
    }

    pub fn fire(&self, node: usize, kind: &str) -> Result<(), String> {
        let n = self.nodes.get(node).ok_or("missing node")?;
        if n.listener_types.iter().any(|k| k == kind) {
            Ok(())
        } else {
            Err(format!(
                "nothing listens to {kind} on {}",
                if n.class_name.is_empty() { &n.tag_name } else { &n.class_name }
            ))
        }
    }

    pub fn focus(&mut self, node: usize) {
        if self.nodes.get(node).map_or(false, |n| n.owner_document.is_some()) {
            self.active_element = Some(node);
        }
    }

    pub fn contains(&self, root: usize, target: usize) -> bool {
        fn walk(doc: &Document, current: usize, target: usize) -> bool {
            if current == target {
                return true;
            }
            doc.nodes
                .get(current)
                .map_or(false, |n| n.child_nodes.iter().any(|c| walk(doc, *c, target)))
        }
        walk(self, root, target)
    }

    pub fn class_list_contains(&self, node: usize, name: &str) -> bool {
        self.nodes.get(node).map_or(false, |n| n.class_list_contains(name))
    }

    pub fn class_add(&mut self, node: usize, name: &str) {
        if let Some(n) = self.nodes.get_mut(node) {
            if !n.class_list_contains(name) {
                n.class_name = format!("{} {}", n.class_name, name).trim().to_string();
            }
        }
    }

    pub fn class_remove(&mut self, node: usize, name: &str) {
        if let Some(n) = self.nodes.get_mut(node) {
            n.class_name = n
                .class_name
                .split_whitespace()
                .filter(|part| *part != name)
                .collect::<Vec<_>>()
                .join(" ");
        }
    }

    pub fn matches(&self, node: usize, selector: &str) -> bool {
        let n = match self.nodes.get(node) {
            Some(n) => n,
            None => return false,
        };
        let target = selector.split_whitespace().last().unwrap_or("");
        if target.starts_with('.') {
            return n.class_list_contains(&target[1..]);
        }
        !target.is_empty() && n.tag_name == target.to_uppercase()
    }

    pub fn query_selector_all(&self, root: usize, selector: &str) -> Vec<usize> {
        fn walk(doc: &Document, node: usize, selector: &str, out: &mut Vec<usize>) {
            if let Some(n) = doc.nodes.get(node) {
                for child in &n.child_nodes {
                    if doc.matches(*child, selector) {
                        out.push(*child);
                    }
                    walk(doc, *child, selector, out);
                }
            }
        }
        let mut out = Vec::new();
        walk(self, root, selector, &mut out);
        out
    }

    pub fn query_selector(&self, root: usize, selector: &str) -> Option<usize> {
        self.query_selector_all(root, selector).into_iter().next()
    }

    pub fn get_element_by_id(&self, id: &str) -> Option<usize> {
        let mut all = self.nodes[self.head].child_nodes.clone();
        all.extend(self.nodes[self.body].child_nodes.clone());
        all.into_iter().find(|idx| self.nodes.get(*idx).map_or(false, |n| n.id == id))
    }

    pub fn set_inner_html(&mut self, node: usize, value: &str) {
        if let Some(n) = self.nodes.get_mut(node) {
            n.html = value.to_string();
            n.child_nodes.clear();
        }
        if value.starts_with('<') {
            if let Err(error) = self.parse_into(node, value) {
                let _ = error;
            }
        }
    }

    pub fn parse_into(&mut self, root: usize, html: &str) -> Result<(), String> {
        let tag_re = Regex::new(r#"<(input|br)([^>]*)/>|</?([a-zA-Z]+)([^>]*)>"#).map_err(|e| e.to_string())?;
        let attr_re = Regex::new(r#"([-\w:]+)="([^"]*)""#).map_err(|e| e.to_string())?;
        let mut stack = vec![root];
        for caps in tag_re.captures_iter(html) {
            let whole = caps.get(0).map(|m| m.as_str()).unwrap_or("");
            let self_closing = caps.get(1).is_some();
            let name = if self_closing {
                caps.get(1).map(|m| m.as_str())
            } else {
                caps.get(3).map(|m| m.as_str())
            };
            let name = match name {
                Some(n) => n,
                None => continue,
            };
            if !self_closing && whole.starts_with("</") {
                if stack.len() > 1 {
                    stack.pop();
                }
                continue;
            }
            let raw = if self_closing {
                caps.get(2).map(|m| m.as_str()).unwrap_or("")
            } else {
                caps.get(4).map(|m| m.as_str()).unwrap_or("")
            };
            let child = self.create_element(name);
            for attr in attr_re.captures_iter(raw) {
                let key = attr.get(1).map(|m| m.as_str()).unwrap_or("");
                let val = attr.get(2).map(|m| m.as_str()).unwrap_or("");
                if key == "class" {
                    if let Some(n) = self.nodes.get_mut(child) {
                        n.class_name = val.to_string();
                    }
                } else {
                    self.set_attribute(child, key, val);
                }
            }
            let parent = *stack.last().ok_or("empty stack")?;
            self.append_child(parent, child);
            if !self_closing {
                stack.push(child);
            }
        }
        Ok(())
    }
}

#[test]
fn dom_tree_matches_fixture_contract() -> Result<(), String> {
    let mut doc = Document::new();
    let parent = doc.create_element("div");
    doc.append_child(doc.body, parent);
    let child = doc.create_element("button");
    doc.append_child(parent, child);
    if let Some(n) = doc.nodes.get_mut(child) {
        n.id = "save".to_string();
    }
    doc.set_attribute(child, "role", "button");
    require_ok(
        doc.nodes[child].hidden == false
            && doc.nodes[child].disabled == false
            && doc.nodes[child].tab_index == 0
            && doc.nodes[child].style.is_empty()
            && doc.nodes[child].value.is_empty()
            && doc.nodes[child].text_content.is_empty()
            && doc.nodes[child].html.is_empty(),
        "node defaults",
    )?;
    require_ok(doc.ready_state == "complete" && doc.listeners.is_empty(), "document defaults")?;
    doc.class_add(child, "primary");
    require_ok(doc.class_list_contains(child, "primary"), "classList add")?;
    doc.class_remove(child, "primary");
    require_ok(!doc.class_list_contains(child, "primary"), "classList remove")?;
    require_ok(doc.get_attribute(child, "role") == Some("button"), "attribute get")?;
    require_ok(doc.has_attribute(child, "role"), "attribute has")?;
    require_ok(doc.contains(parent, child), "contains descendant")?;
    doc.remove(child);
    require_ok(!doc.contains(parent, child), "remove detaches node")?;
    doc.append_child(doc.body, child);
    require_ok(doc.get_element_by_id("save") == Some(child), "getElementById finds body child")?;
    Ok(())
}

#[test]
fn listeners_focus_and_query_selector_match_stub() -> Result<(), String> {
    let mut doc = Document::new();
    let button = doc.create_element("button");
    doc.append_child(doc.body, button);
    doc.class_add(button, "primary");
    doc.set_attribute(button, "data-id", "x");
    let fire_missing = doc.fire(button, "click");
    require_ok(fire_missing.is_err(), "fire throws when nothing listens")?;
    doc.add_event_listener(button, "click");
    doc.fire(button, "click")?;
    doc.focus(button);
    require_ok(doc.active_element == Some(button), "focus records activeElement")?;
    require_ok(doc.query_selector(doc.body, ".primary") == Some(button), "class query")?;
    require_ok(doc.query_selector(doc.body, "button") == Some(button), "tag query")?;
    require_ok(doc.query_selector(doc.body, "input").is_none(), "missing query is none")?;
    Ok(())
}

#[test]
fn inner_html_parser_builds_picker_shape() -> Result<(), String> {
    let mut doc = Document::new();
    let overlay = doc.create_element("div");
    doc.append_child(doc.body, overlay);
    doc.set_inner_html(
        overlay,
        "<div class=\"gb-picker\" role=\"dialog\"><input class=\"search\" aria-label=\"Filter\"/><button class=\"pick\" data-id=\"42\">Pick</button></div>",
    );
    let picker = doc.query_selector(overlay, ".gb-picker").ok_or("picker missing")?;
    require_ok(doc.get_attribute(picker, "role") == Some("dialog"), "role attr")?;
    let input = doc.query_selector(overlay, ".search").ok_or("input missing")?;
    require_ok(doc.get_attribute(input, "aria-label") == Some("Filter"), "self closing input attr")?;
    require_ok(doc.nodes[picker].child_nodes.len() == 2, "siblings under picker")?;
    require_ok(doc.nodes[overlay].child_nodes.len() == 1, "closing tag pops stack")?;
    let button = doc.query_selector(overlay, ".pick").ok_or("button missing")?;
    require_ok(doc.get_attribute(button, "data-id") == Some("42"), "data attribute")?;
    Ok(())
}

fn require_ok(condition: bool, message: &str) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(message.to_string())
    }
}
