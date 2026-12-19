//! Minimal arena DOM mirroring the FakeNode stub in 3218_goal_picker_test.js.

use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub struct Node {
    pub tag: String,
    pub class_name: String,
    pub attributes: BTreeMap<String, String>,
    pub children: Vec<usize>,
    pub parent: Option<usize>,
    pub hidden: bool,
    pub text: String,
    pub value: String,
}

#[derive(Debug, Default)]
pub struct Dom {
    pub nodes: Vec<Node>,
}

impl Dom {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn create_element(&mut self, tag: &str) -> usize {
        let id = self.nodes.len();
        self.nodes.push(Node {
            tag: tag.to_uppercase(),
            class_name: String::new(),
            attributes: BTreeMap::new(),
            children: Vec::new(),
            parent: None,
            hidden: false,
            text: String::new(),
            value: String::new(),
        });
        id
    }

    pub fn set_class(&mut self, id: usize, class_name: &str) {
        if let Some(node) = self.nodes.get_mut(id) {
            node.class_name = class_name.to_string();
        }
    }

    pub fn set_attr(&mut self, id: usize, name: &str, value: &str) {
        if let Some(node) = self.nodes.get_mut(id) {
            node.attributes.insert(name.to_string(), value.to_string());
            if name == "hidden" {
                node.hidden = true;
            }
        }
    }

    pub fn get_attr(&self, id: usize, name: &str) -> Option<String> {
        self.nodes
            .get(id)
            .and_then(|node| node.attributes.get(name).cloned())
    }

    pub fn has_attr(&self, id: usize, name: &str) -> bool {
        self.nodes
            .get(id)
            .map(|node| node.attributes.contains_key(name))
            .unwrap_or(false)
    }

    pub fn append_child(&mut self, parent: usize, child: usize) {
        if let Some(node) = self.nodes.get_mut(child) {
            node.parent = Some(parent);
        }
        if let Some(node) = self.nodes.get_mut(parent) {
            node.children.push(child);
        }
    }

    pub fn remove_child(&mut self, parent: usize, child: usize) {
        if let Some(node) = self.nodes.get_mut(parent) {
            node.children.retain(|entry| *entry != child);
        }
        if let Some(node) = self.nodes.get_mut(child) {
            node.parent = None;
        }
    }

    pub fn remove(&mut self, id: usize) {
        if let Some(parent) = self.nodes.get(id).and_then(|node| node.parent) {
            self.remove_child(parent, id);
        }
    }

    pub fn first_child(&self, id: usize) -> Option<usize> {
        self.nodes
            .get(id)
            .and_then(|node| node.children.first().copied())
    }

    pub fn set_text(&mut self, id: usize, value: &str) {
        let children = match self.nodes.get_mut(id) {
            Some(node) => {
                node.text = value.to_string();
                std::mem::take(&mut node.children)
            }
            None => return,
        };
        for child in children {
            if let Some(child_node) = self.nodes.get_mut(child) {
                child_node.parent = None;
            }
        }
    }

    pub fn text_content(&self, id: usize) -> String {
        let Some(node) = self.nodes.get(id) else {
            return String::new();
        };
        if node.children.is_empty() {
            return node.text.clone();
        }
        node.children
            .iter()
            .map(|child| self.text_content(*child))
            .collect::<Vec<String>>()
            .join("")
    }

    pub fn set_value(&mut self, id: usize, value: &str) {
        if let Some(node) = self.nodes.get_mut(id) {
            node.value = value.to_string();
        }
    }

    pub fn value(&self, id: usize) -> String {
        self.nodes
            .get(id)
            .map(|node| node.value.clone())
            .unwrap_or_default()
    }

    pub fn all(&self, id: usize) -> Vec<usize> {
        let mut out = Vec::new();
        fn walk(dom: &Dom, id: usize, out: &mut Vec<usize>) {
            let Some(node) = dom.nodes.get(id) else {
                return;
            };
            for child in &node.children {
                out.push(*child);
                walk(dom, *child, out);
            }
        }
        walk(self, id, &mut out);
        out
    }

    pub fn query_selector_all(&self, id: usize, selector: &str) -> Vec<usize> {
        let nodes = self.all(id);
        if selector.starts_with('.') {
            let name = &selector[1..];
            return nodes
                .into_iter()
                .filter(|candidate| {
                    self.nodes
                        .get(*candidate)
                        .map(|node| node.class_name.split_whitespace().any(|part| part == name))
                        .unwrap_or(false)
                })
                .collect();
        }
        if selector.starts_with('[') && selector.ends_with(']') {
            let name = &selector[1..selector.len() - 1];
            return nodes
                .into_iter()
                .filter(|candidate| self.has_attr(*candidate, name))
                .collect();
        }
        let upper = selector.to_uppercase();
        nodes
            .into_iter()
            .filter(|candidate| {
                self.nodes
                    .get(*candidate)
                    .map(|node| node.tag == upper)
                    .unwrap_or(false)
            })
            .collect()
    }

    pub fn query_selector(&self, id: usize, selector: &str) -> Option<usize> {
        self.query_selector_all(id, selector).into_iter().next()
    }
}
