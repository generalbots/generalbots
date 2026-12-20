//! Pure DOM/model helpers for the docs structure port.

use super::structure_model::{
    compute_numbering, esc, field_html, find_target, heading_level, kind_label, label, Record,
    StructureConfig, Target,
};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub(super) struct Node {
    pub(super) tag: String,
    pub(super) attrs: BTreeMap<String, String>,
    pub(super) text: String,
    pub(super) children: Vec<usize>,
}

pub(super) struct Dom {
    pub(super) nodes: Vec<Node>,
    pub(super) root: usize,
}

impl Dom {
    pub(super) fn new() -> Self {
        let root = Node {
            tag: "article".to_string(),
            attrs: BTreeMap::new(),
            text: String::new(),
            children: Vec::new(),
        };
        Self { nodes: vec![root], root: 0 }
    }

    pub(super) fn create(&mut self, tag: &str, text: &str) -> usize {
        let node = Node {
            tag: tag.to_lowercase(),
            attrs: BTreeMap::new(),
            text: text.to_string(),
            children: Vec::new(),
        };
        self.nodes.push(node);
        self.nodes.len() - 1
    }

    pub(super) fn append(&mut self, parent: usize, child: usize) {
        self.nodes[parent].children.push(child);
    }

    pub(super) fn insert_first(&mut self, parent: usize, child: usize) {
        self.nodes[parent].children.insert(0, child);
    }

    pub(super) fn set_attr(&mut self, node: usize, name: &str, value: &str) {
        self.nodes[node].attrs.insert(name.to_string(), value.to_string());
    }

    pub(super) fn attr(&self, node: usize, name: &str) -> String {
        match self.nodes[node].attrs.get(name) {
            Some(value) => value.clone(),
            None => String::new(),
        }
    }

    pub(super) fn class_of(&self, node: usize) -> String {
        self.attr(node, "class")
    }

    pub(super) fn text_content(&self, node: usize) -> String {
        let current = &self.nodes[node];
        if current.children.is_empty() {
            return current.text.clone();
        }
        let mut out = String::new();
        for child in &current.children {
            out.push_str(&self.text_content(*child));
        }
        out
    }

    pub(super) fn text_without_labels(&self, node: usize) -> String {
        let current = &self.nodes[node];
        if current.children.is_empty() {
            return current.text.clone();
        }
        let mut out = String::new();
        for child in &current.children {
            if self.class_of(*child).split_whitespace().any(|name| name == "gb-num-label") {
                continue;
            }
            out.push_str(&self.text_without_labels(*child));
        }
        out
    }

    pub(super) fn matches(&self, node: usize, selector: &str) -> bool {
        let current = &self.nodes[node];
        if let Some(attr) = selector.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            if let Some((name, value)) = attr.split_once('=') {
                let wanted = value.trim_matches('"').trim_matches('\'');
                return match current.attrs.get(name.trim()) {
                    Some(value) => value == wanted,
                    None => false,
                };
            }
            return current.attrs.contains_key(attr.trim());
        }
        if let Some(class) = selector.strip_prefix('.') {
            return self.class_of(node).split_whitespace().any(|name| name == class);
        }
        current.tag.eq_ignore_ascii_case(selector)
    }

    pub(super) fn query_all(&self, root: usize, selector: &str) -> Vec<usize> {
        let parts: Vec<&str> = selector.split(',').map(|part| part.trim()).collect();
        let mut out = Vec::new();
        self.walk(root, &parts, &mut out);
        out
    }

    pub(super) fn walk(&self, node: usize, parts: &[&str], out: &mut Vec<usize>) {
        for child in &self.nodes[node].children {
            if parts.iter().any(|part| self.matches(*child, part)) {
                out.push(*child);
            }
            self.walk(*child, parts, out);
        }
    }

    pub(super) fn query_one(&self, root: usize, selector: &str) -> Option<usize> {
        self.query_all(root, selector).into_iter().next()
    }

    pub(super) fn targets_from(&self, root: usize) -> Vec<Target> {
        let mut out = Vec::new();
        let headings = self.query_all(root, "h1,h2,h3,h4,h5,h6");
        for (index, node) in headings.iter().enumerate() {
            let id_attr = self.attr(*node, "id");
            let toc_attr = self.attr(*node, "data-gb-toc-anchor");
            let id = if !id_attr.is_empty() {
                id_attr
            } else if !toc_attr.is_empty() {
                toc_attr
            } else {
                format!("sec-{}", index + 1)
            };
            self.push_target(&mut out, *node, &id, "heading");
        }
        for node in self.query_all(root, "[data-gb-bookmark]") {
            let id = self.attr(node, "id");
            self.push_target(&mut out, node, &id, "bookmark");
        }
        for node in self.query_all(root, "[data-gb-caption]") {
            let kind = if self.attr(node, "data-gb-caption-kind") == "table" {
                "table"
            } else {
                "figure"
            };
            let id = self.attr(node, "data-gb-caption-id");
            self.push_target(&mut out, node, &id, kind);
        }
        out
    }

    pub(super) fn push_target(&self, out: &mut Vec<Target>, node: usize, id: &str, kind: &str) {
        if id.is_empty() {
            return;
        }
        let title = {
            let value = self.attr(node, "data-gb-title");
            if !value.is_empty() {
                value
            } else {
                let caption = self.attr(node, "data-gb-caption-title");
                if !caption.is_empty() {
                    caption
                } else {
                    let bookmark = self.attr(node, "data-gb-bookmark");
                    if !bookmark.is_empty() {
                        bookmark
                    } else {
                        self.text_content(node).trim().to_string()
                    }
                }
            }
        };
        out.push(Target {
            id: id.to_string(),
            kind: kind.to_string(),
            number: self.attr(node, "data-gb-num"),
            text: title,
            prefix: if kind == "figure" || kind == "table" {
                kind_label(kind).to_string()
            } else {
                String::new()
            },
            page: self.attr(node, "data-gb-page"),
        });
    }

    pub(super) fn headings(&self, root: usize) -> Vec<usize> {
        self.query_all(root, "h1,h2,h3,h4,h5,h6")
    }

    pub(super) fn clear_labels(&mut self, root: usize) {
        let labels = self.query_all(root, ".gb-num-label");
        for label in labels {
            for parent in 0..self.nodes.len() {
                let before = self.nodes[parent].children.len();
                self.nodes[parent].children.retain(|child| *child != label);
                if self.nodes[parent].children.len() != before {
                    break;
                }
            }
        }
    }

    pub(super) fn render_numbering(&mut self, root: usize, config: &StructureConfig) -> Vec<String> {
        let headings = self.headings(root);
        let records: Vec<Record> = headings
            .iter()
            .map(|node| Record {
                level: match heading_level(&self.nodes[*node].tag) {
                    0 => 1,
                    value => value,
                },
                restart: self.attr(*node, "data-gb-num-restart") == "1",
            })
            .collect();
        let labels = compute_numbering(&records, config);
        self.clear_labels(root);
        for (index, heading) in headings.iter().enumerate() {
            let label = match labels.get(index) {
                Some(value) => value.clone(),
                None => String::new(),
            };
            self.set_attr(*heading, "data-gb-num", &label);
            let level = match heading_level(&self.nodes[*heading].tag) {
                0 => 1,
                value => value,
            };
            self.set_attr(*heading, "data-gb-num-level", &level.to_string());
            let clean = self.text_without_labels(*heading).trim().to_string();
            self.set_attr(*heading, "data-gb-title", &clean);
            let span = self.create("span", &format!("{label}\u{a0}"));
            self.set_attr(span, "class", "gb-num-label");
            self.set_attr(span, "contenteditable", "false");
            self.insert_first(*heading, span);
        }
        labels
    }

    pub(super) fn update_fields(&mut self, root: usize) {
        let targets = self.targets_from(root);
        let fields = self.query_all(root, "[data-gb-field]");
        for field in fields {
            if self.attr(field, "data-gb-field") != "xref" {
                continue;
            }
            let target_id = self.attr(field, "data-gb-field-target");
            let kind = self.attr(field, "data-gb-field-kind");
            let kind_opt = if kind.is_empty() { None } else { Some(kind.as_str()) };
            let text = match find_target(&targets, &target_id, kind_opt) {
                Some(target) => {
                    let raw_format = self.attr(field, "data-gb-field-format");
                    let format = if raw_format.is_empty() { "full" } else { raw_format.as_str() };
                    label(target, format)
                }
                None => String::new(),
            };
            let label_el = self.query_one(field, ".gb-field-label").or_else(|| {
                self.nodes[field].children.first().cloned()
            });
            if let Some(label_node) = label_el {
                self.nodes[label_node].children.clear();
                self.nodes[label_node].text = text;
            }
        }
    }

    pub(super) fn renumber_captions(&mut self, root: usize) {
        let mut figures = 0;
        let mut tables = 0;
        let caps = self.query_all(root, "[data-gb-caption]");
        for cap in caps {
            let kind = if self.attr(cap, "data-gb-caption-kind") == "table" {
                "table"
            } else {
                "figure"
            };
            let count = if kind == "table" {
                tables += 1;
                tables
            } else {
                figures += 1;
                figures
            };
            self.set_attr(cap, "data-gb-num", &count.to_string());
            if let Some(prefix) = self.query_one(cap, ".gb-caption-prefix") {
                let text = format!("{} {}:", kind_label(kind), count);
                self.nodes[prefix].children.clear();
                self.nodes[prefix].text = text;
            }
        }
    }
}

pub(super) fn make_caption(dom: &mut Dom, kind: &str, id: &str, title: &str) -> usize {
    let node = dom.create("p", "");
    dom.set_attr(node, "data-gb-caption", "1");
    dom.set_attr(node, "data-gb-caption-kind", kind);
    dom.set_attr(node, "data-gb-caption-id", id);
    dom.set_attr(node, "data-gb-num", "9");
    dom.set_attr(node, "data-gb-caption-title", title);
    let prefix = dom.create("span", "<stale>");
    dom.set_attr(prefix, "class", "gb-caption-prefix");
    dom.append(node, prefix);
    let text = dom.create("span", title);
    dom.set_attr(text, "class", "gb-caption-text");
    dom.append(node, text);
    node
}

pub(super) fn make_field(dom: &mut Dom, target_id: &str, kind: &str, format: &str) -> usize {
    let field = dom.create("span", "");
    dom.set_attr(field, "data-gb-field", "xref");
    dom.set_attr(field, "data-gb-field-target", target_id);
    dom.set_attr(field, "data-gb-field-kind", kind);
    dom.set_attr(field, "data-gb-field-format", format);
    let label = dom.create("span", "");
    dom.set_attr(label, "class", "gb-field-label");
    dom.append(field, label);
    field
}

pub(super) fn list_html(dom: &Dom, root: usize, kind: &str) -> String {
    let caps: Vec<usize> = dom
        .query_all(root, "[data-gb-caption]")
        .into_iter()
        .filter(|node| {
            let actual = if dom.attr(*node, "data-gb-caption-kind") == "table" {
                "table"
            } else {
                "figure"
            };
            actual == kind
        })
        .collect();
    if caps.is_empty() {
        return String::new();
    }
    let targets = dom.targets_from(root);
    let title = if kind == "table" { "Table of tables" } else { "Table of figures" };
    let mut html = format!(
        "<div class=\"gb-structure-list\" data-gb-structure-list=\"{kind}\">\
         <p class=\"gb-structure-list-title\">{}</p>",
        esc(title)
    );
    for node in caps {
        let id = dom.attr(node, "data-gb-caption-id");
        let line = match find_target(&targets, &id, Some(kind)) {
            Some(target) => field_html(target, "full"),
            None => format!("<span>{}</span>", esc(&dom.attr(node, "data-gb-caption-title"))),
        };
        html.push_str(&format!("<p class=\"gb-structure-list-entry\">{line}</p>"));
    }
    html.push_str("</div>");
    html
}
