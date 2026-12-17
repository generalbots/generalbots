//! Rust port of botui/ui/suite/tests/webtest-ui-mobile-office/01_dom.js.
//! The JS file is a fake DOM fixture with selector matching; this port keeps
//! the source contract assertions and mirrors the DOM/selector behaviour in a
//! pure-Rust mini DOM so no JavaScript VM is launched.

use super::support::{require_text, suite};
use std::collections::BTreeMap;

const DOM: &str = "tests/webtest-ui-mobile-office/01_dom.js";

struct Node {
    tag: String,
    id: String,
    attrs: BTreeMap<String, String>,
    classes: Vec<String>,
    parent: Option<usize>,
    children: Vec<usize>,
    text: String,
}

struct MiniDom {
    nodes: Vec<Node>,
}

impl MiniDom {
    fn new() -> Self {
        Self { nodes: Vec::new() }
    }

    fn create(&mut self, tag: &str) -> usize {
        self.nodes.push(Node {
            tag: tag.to_uppercase(),
            id: String::new(),
            attrs: BTreeMap::new(),
            classes: Vec::new(),
            parent: None,
            children: Vec::new(),
            text: String::new(),
        });
        self.nodes.len() - 1
    }

    fn set_attr(&mut self, node: usize, name: &str, value: &str) {
        if let Some(entry) = self.nodes.get_mut(node) {
            entry.attrs.insert(name.to_string(), value.to_string());
            if name == "class" {
                entry.classes = value.split_whitespace().map(|part| part.to_string()).collect();
            }
            if name == "id" {
                entry.id = value.to_string();
            }
        }
    }

    fn get_attr(&self, node: usize, name: &str) -> Option<&str> {
        self.nodes.get(node).and_then(|entry| entry.attrs.get(name)).map(|value| value.as_str())
    }

    fn class_add(&mut self, node: usize, class: &str) {
        if let Some(entry) = self.nodes.get_mut(node) {
            if !entry.classes.iter().any(|existing| existing == class) {
                entry.classes.push(class.to_string());
            }
        }
    }

    fn class_remove(&mut self, node: usize, class: &str) {
        if let Some(entry) = self.nodes.get_mut(node) {
            entry.classes.retain(|existing| existing != class);
        }
    }

    fn class_contains(&self, node: usize, class: &str) -> bool {
        match self.nodes.get(node) {
            Some(entry) => entry.classes.iter().any(|existing| existing == class),
            None => false,
        }
    }

    fn class_toggle(&mut self, node: usize, class: &str, force: Option<bool>) -> bool {
        let present = self.class_contains(node, class);
        let next = match force {
            Some(value) => value,
            None => !present,
        };
        if next && !present {
            self.class_add(node, class);
        }
        if !next && present {
            self.class_remove(node, class);
        }
        next
    }

    fn append(&mut self, parent: usize, child: usize) {
        if let Some(entry) = self.nodes.get_mut(child) {
            entry.parent = Some(parent);
        }
        if let Some(entry) = self.nodes.get_mut(parent) {
            entry.children.push(child);
        }
    }

    fn insert_before(&mut self, parent: usize, child: usize, reference: Option<usize>) {
        if let Some(entry) = self.nodes.get_mut(child) {
            entry.parent = Some(parent);
        }
        let position = match reference {
            Some(reference) => self
                .nodes
                .get(parent)
                .and_then(|entry| entry.children.iter().position(|item| *item == reference)),
            None => None,
        };
        if let Some(entry) = self.nodes.get_mut(parent) {
            match position {
                Some(index) => entry.children.insert(index, child),
                None => entry.children.push(child),
            }
        }
    }

    fn remove_child(&mut self, parent: usize, child: usize) {
        if let Some(entry) = self.nodes.get_mut(parent) {
            entry.children.retain(|item| *item != child);
        }
        if let Some(entry) = self.nodes.get_mut(child) {
            entry.parent = None;
        }
    }

    fn text_content(&self, node: usize) -> String {
        let entry = match self.nodes.get(node) {
            Some(entry) => entry,
            None => return String::new(),
        };
        if entry.children.is_empty() || entry.tag == "#TEXT" {
            return entry.text.clone();
        }
        let mut out = String::new();
        for child in &entry.children {
            out.push_str(&self.text_content(*child));
        }
        out
    }

    fn matches_simple(&self, node: usize, selector: &str) -> bool {
        let sel = selector.trim();
        let entry = match self.nodes.get(node) {
            Some(entry) => entry,
            None => return false,
        };
        if sel == "*" {
            return true;
        }
        if sel.is_empty() {
            return false;
        }
        if let Some(rest) = sel.strip_prefix('[') {
            if let Some(inner) = rest.strip_suffix(']') {
                return matches_attr(entry, inner);
            }
        }
        if let Some(pos) = sel.find('[') {
            if let Some(inner) = sel[pos + 1..].strip_suffix(']') {
                let tag = &sel[..pos];
                return entry.tag == tag.to_uppercase() && matches_attr(entry, inner);
            }
        }
        if let Some(pos) = sel.find('.') {
            let tag = &sel[..pos];
            let class = &sel[pos + 1..];
            return (tag.is_empty() || entry.tag == tag.to_uppercase())
                && entry.classes.iter().any(|item| item == class);
        }
        if let Some(id) = sel.strip_prefix('#') {
            return entry.id == id;
        }
        entry.tag == sel.to_uppercase()
    }

    fn walk_order(&self, root: usize) -> Vec<usize> {
        let mut out = Vec::new();
        self.collect_walk(root, &mut out);
        out
    }

    fn collect_walk(&self, node: usize, out: &mut Vec<usize>) {
        out.push(node);
        if let Some(entry) = self.nodes.get(node) {
            for child in &entry.children {
                self.collect_walk(*child, out);
            }
        }
    }

    fn find(&self, root: usize, selector: &str) -> Vec<usize> {
        let parts: Vec<&str> = selector.split_whitespace().collect();
        if parts.is_empty() {
            return Vec::new();
        }
        let last = parts[parts.len() - 1];
        let mut out = Vec::new();
        for candidate in self.walk_order(root) {
            if candidate == root || !self.matches_simple(candidate, last) {
                continue;
            }
            let mut index = parts.len() as isize - 2;
            let mut ancestor = self.nodes.get(candidate).and_then(|entry| entry.parent);
            while index >= 0 {
                let current = match ancestor {
                    Some(value) => value,
                    None => break,
                };
                if self.matches_simple(current, parts[index as usize]) {
                    index -= 1;
                }
                ancestor = self.nodes.get(current).and_then(|entry| entry.parent);
            }
            if index < 0 && !out.contains(&candidate) {
                out.push(candidate);
            }
        }
        out
    }

    fn query_all(&self, root: usize, selector: &str) -> Vec<usize> {
        let mut out = Vec::new();
        for part in selector.split(',') {
            for node in self.find(root, part) {
                if !out.contains(&node) {
                    out.push(node);
                }
            }
        }
        out
    }

    fn closest(&self, start: usize, selector: &str) -> Option<usize> {
        let mut current = Some(start);
        while let Some(node) = current {
            if self.matches_simple(node, selector) {
                return Some(node);
            }
            current = self.nodes.get(node).and_then(|entry| entry.parent);
        }
        None
    }

    fn by_class(&self, root: usize, class: &str) -> Vec<usize> {
        self.walk_order(root)
            .into_iter()
            .filter(|node| *node != root && self.class_contains(*node, class))
            .collect()
    }
}

fn matches_attr(entry: &Node, expr: &str) -> bool {
    if let Some((name, raw_value)) = expr.split_once('=') {
        let value = raw_value.trim().trim_matches('"').trim_matches('\'');
        match entry.attrs.get(name.trim()) {
            Some(found) => found == value,
            None => false,
        }
    } else {
        entry.attrs.contains_key(expr.trim())
    }
}

#[test]
fn mobile_office_dom_source_exports_fake_node_and_selectors() {
    let source = suite(DOM);
    for needle in [
        "function walk(root, fn) {",
        "function matchesSimple(node, selector) {",
        "function queryAll(root, selector) {",
        "function find(root, selector, all) {",
        "function FakeNode(tag, ownerDoc) {",
        "this.dataset = new Proxy({}, {",
        "this.classList = {",
        "Object.defineProperty(FakeNode.prototype, \"className\", {",
        "Object.defineProperty(FakeNode.prototype, \"textContent\", {",
        "FakeNode.prototype.appendChild = function (child) {",
        "FakeNode.prototype.insertBefore = function (child, ref) {",
        "FakeNode.prototype.removeChild = function (child) {",
        "FakeNode.prototype.addEventListener = function (type, fn) {",
        "FakeNode.prototype.dispatchEvent = function (event) {",
        "FakeNode.prototype.querySelector = function (selector) { return find(this, selector, false); };",
        "FakeNode.prototype.querySelectorAll = function (selector) { return queryAll(this, selector); };",
        "FakeNode.prototype.closest = function (selector) {",
        "function makeDocument() {",
        "function el(tag, attrs) {",
        "function byClass(node, cls) {",
        "module.exports = { FakeNode, makeDocument, el, walk, matchesSimple, find, byClass };",
    ] {
        require_text(&source, needle, "DOM fixture contract");
    }
}

#[test]
fn mobile_office_dom_mini_model_matches_selectors_and_mutations() {
    let mut dom = MiniDom::new();
    let body = dom.create("body");
    let main = dom.create("div");
    dom.set_attr(main, "class", "docs-main shell");
    let article = dom.create("article");
    dom.set_attr(article, "class", "docs-doc-view");
    dom.set_attr(article, "contenteditable", "true");
    let button = dom.create("button");
    dom.set_attr(button, "id", "docsSidebarClose");
    let input = dom.create("input");
    dom.set_attr(input, "type", "file");
    dom.append(body, main);
    dom.append(main, article);
    dom.append(main, button);
    dom.append(main, input);
    dom.nodes[article].text = "hello".to_string();

    assert!(dom.matches_simple(main, "div.docs-main"));
    assert!(dom.matches_simple(main, ".docs-main"));
    assert!(dom.matches_simple(button, "#docsSidebarClose"));
    assert!(dom.matches_simple(input, "input[type=\"file\"]"));
    assert!(dom.matches_simple(input, "[type=\"file\"]"));
    assert!(dom.matches_simple(article, "article[contenteditable]"));
    assert!(dom.matches_simple(article, "[contenteditable]"));
    assert_eq!(dom.find(body, "div .docs-doc-view"), vec![article]);
    assert_eq!(dom.query_all(body, "button, article"), vec![button, article]);
    assert_eq!(dom.by_class(body, "docs-doc-view"), vec![article]);
    assert_eq!(dom.closest(article, "div.docs-main"), Some(main));
    assert_eq!(dom.text_content(main), "hello");
    assert_eq!(dom.get_attr(input, "type"), Some("file"));

    assert!(!dom.class_contains(button, "active"));
    assert!(dom.class_toggle(button, "active", None));
    assert!(dom.class_contains(button, "active"));
    assert!(!dom.class_toggle(button, "active", Some(false)));
    dom.class_add(article, "open");
    dom.class_remove(article, "docs-doc-view");
    assert!(dom.class_contains(article, "open"));
    assert!(!dom.class_contains(article, "docs-doc-view"));

    let extra = dom.create("span");
    dom.nodes[extra].text = " world".to_string();
    dom.insert_before(main, extra, Some(article));
    assert_eq!(dom.nodes[main].children[0], extra, "insertBefore places before ref");
    assert_eq!(dom.text_content(main), " worldhello");
    dom.remove_child(main, extra);
    assert_eq!(dom.text_content(main), "hello");
    assert_eq!(dom.nodes[extra].parent, None);
}
