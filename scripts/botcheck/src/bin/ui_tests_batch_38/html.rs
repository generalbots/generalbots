use std::collections::BTreeMap;
use self::part2::{find_tag_end, parse_attrs};

#[derive(Clone, Debug)]
pub struct Node {
    pub tag: String,
    pub attrs: BTreeMap<String, String>,
    pub text: String,
    pub children: Vec<usize>,
    pub parent: Option<usize>,
    pub hidden: bool,
    pub checked: bool,
    pub disabled: bool,
    pub value: String,
    pub style_display: String,
    pub clicks: usize,
}

impl Node {
    fn new(tag: &str) -> Self {
        Self {
            tag: tag.to_ascii_lowercase(),
            attrs: BTreeMap::new(),
            text: String::new(),
            children: Vec::new(),
            parent: None,
            hidden: false,
            checked: false,
            disabled: false,
            value: String::new(),
            style_display: String::new(),
            clicks: 0,
        }
    }
}

pub struct Document {
    pub nodes: Vec<Node>,
    pub body: usize,
    pub active_element: Option<usize>,
}

const VOID_TAGS: &[&str] = &[
    "input", "img", "br", "hr", "meta", "link", "source", "path", "circle",
    "line", "rect", "polygon", "polyline", "use", "stop",
];

impl Document {
    pub fn new() -> Self {
        let body = 0;
        Self {
            nodes: vec![Node::new("body")],
            body,
            active_element: None,
        }
    }

    pub fn from_fragment(html: &str) -> Self {
        let mut doc = Self::new();
        let root = doc.body;
        doc.parse_into(root, html);
        doc
    }

    pub fn parse_into(&mut self, root: usize, html: &str) {
        self.nodes[root].children.clear();
        self.nodes[root].text.clear();
        let bytes = html.as_bytes();
        let mut i = 0usize;
        let mut stack: Vec<usize> = vec![root];
        while i < bytes.len() {
            if bytes[i] == b'<' {
                if html[i..].starts_with("<!--") {
                    match html[i + 4..].find("-->") {
                        Some(offset) => i = i + 4 + offset + 3,
                        None => break,
                    }
                    continue;
                }
                if html[i..].starts_with("<!") || html[i..].starts_with("<?") {
                    match html[i..].find('>') {
                        Some(offset) => i = i + offset + 1,
                        None => break,
                    }
                    continue;
                }
                let Some(end) = find_tag_end(html, i) else {
                    break;
                };
                let inner = html[i + 1..end].trim();
                if let Some(rest) = inner.strip_prefix('/') {
                    let close_tag = rest
                        .split_whitespace()
                        .next()
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    if let Some(pos) = stack
                        .iter()
                        .rposition(|&id| self.nodes[id].tag == close_tag)
                    {
                        if pos > 0 {
                            stack.truncate(pos);
                        }
                    }
                } else {
                    let self_closing = inner.ends_with('/');
                    let name_end = inner
                        .char_indices()
                        .find(|(_, ch)| ch.is_whitespace() || *ch == '/')
                        .map(|(index, _)| index)
                        .unwrap_or(inner.len());
                    let tag = inner[..name_end].to_ascii_lowercase();
                    if !tag.is_empty() {
                        let mut node = Node::new(&tag);
                        parse_attrs(&inner[name_end..], &mut node);
                        node.hidden = node.attrs.contains_key("hidden");
                        node.disabled = node.attrs.contains_key("disabled");
                        node.checked = node.attrs.contains_key("checked");
                        node.value = node.attrs.get("value").cloned().unwrap_or_default();
                        if let Some(style) = node.attrs.get("style") {
                            if style
                                .split(';')
                                .any(|part| part.replace(' ', "").eq_ignore_ascii_case("display:none"))
                            {
                                node.style_display = "none".to_string();
                            }
                        }
                        let id = self.nodes.len();
                        let parent = *stack.last().unwrap_or(&root);
                        node.parent = Some(parent);
                        self.nodes.push(node);
                        self.nodes[parent].children.push(id);
                        if !self_closing && !VOID_TAGS.contains(&tag.as_str()) {
                            stack.push(id);
                        }
                    }
                }
                i = end + 1;
            } else {
                let next = html[i..].find('<').map(|offset| i + offset).unwrap_or(bytes.len());
                let text = &html[i..next];
                if !text.is_empty() {
                    if let Some(&current) = stack.last() {
                        self.nodes[current].text.push_str(text);
                    }
                }
                i = next;
            }
        }
    }

    pub fn create_element(&mut self, tag: &str) -> usize {
        let id = self.nodes.len();
        self.nodes.push(Node::new(tag));
        id
    }

    pub fn append_child(&mut self, parent: usize, child: usize) {
        if let Some(old) = self.nodes[child].parent.take() {
            self.nodes[old].children.retain(|&id| id != child);
        }
        self.nodes[child].parent = Some(parent);
        self.nodes[parent].children.push(child);
    }

    pub fn insert_before(&mut self, parent: usize, child: usize, reference: Option<usize>) {
        if let Some(old) = self.nodes[child].parent.take() {
            self.nodes[old].children.retain(|&id| id != child);
        }
        self.nodes[child].parent = Some(parent);
        let at = reference
            .and_then(|ref_id| self.nodes[parent].children.iter().position(|&id| id == ref_id));
        match at {
            Some(index) => self.nodes[parent].children.insert(index, child),
            None => self.nodes[parent].children.push(child),
        }
    }

    pub fn remove_child(&mut self, parent: usize, child: usize) {
        self.nodes[parent].children.retain(|&id| id != child);
        if self.nodes[child].parent == Some(parent) {
            self.nodes[child].parent = None;
        }
    }

    pub fn detach(&mut self, child: usize) {
        if let Some(parent) = self.nodes[child].parent.take() {
            self.nodes[parent].children.retain(|&id| id != child);
        }
    }

    pub fn set_inner_html(&mut self, node: usize, html: &str) {
        self.parse_into(node, html);
    }

    pub fn set_id(&mut self, node: usize, id: &str) {
        self.nodes[node]
            .attrs
            .insert("id".to_string(), id.to_string());
    }

    pub fn id(&self, node: usize) -> &str {
        self.nodes[node]
            .attrs
            .get("id")
            .map(String::as_str)
            .unwrap_or("")
    }

    pub fn set_class_name(&mut self, node: usize, class: &str) {
        self.nodes[node]
            .attrs
            .insert("class".to_string(), class.to_string());
    }

    pub fn class_names(&self, node: usize) -> Vec<&str> {
        self.nodes[node]
            .attrs
            .get("class")
            .map(|value| value.split_whitespace().collect())
            .unwrap_or_default()
    }

    pub fn class_name(&self, node: usize) -> String {
        self.class_names(node).join(" ")
    }

    pub fn has_class(&self, node: usize, name: &str) -> bool {
        self.class_names(node).iter().any(|item| *item == name)
    }

    pub fn add_class(&mut self, node: usize, name: &str) {
        if self.has_class(node, name) {
            return;
        }
        let mut classes = self.class_name(node);
        if !classes.is_empty() {
            classes.push(' ');
        }
        classes.push_str(name);
        self.set_class_name(node, &classes);
    }

    pub fn toggle_class(&mut self, node: usize, name: &str, force: Option<bool>) {
        let on = force.unwrap_or_else(|| !self.has_class(node, name));
        if on {
            self.add_class(node, name);
        } else {
            let kept: Vec<&str> = self
                .class_names(node)
                .into_iter()
                .filter(|item| *item != name)
                .collect();
            self.set_class_name(node, &kept.join(" "));
        }
    }

    pub fn attr(&self, node: usize, name: &str) -> Option<&str> {
        self.nodes[node]
            .attrs
            .get(&name.to_ascii_lowercase())
            .map(String::as_str)
    }

    pub fn set_attr(&mut self, node: usize, name: &str, value: &str) {
        self.nodes[node]
            .attrs
            .insert(name.to_ascii_lowercase(), value.to_string());
    }

    pub fn remove_attr(&mut self, node: usize, name: &str) {
        let key = name.to_ascii_lowercase();
        self.nodes[node].attrs.remove(&key);
        if key == "hidden" {
            self.nodes[node].hidden = false;
        }
    }

    pub fn set_hidden(&mut self, node: usize, hidden: bool) {
        self.nodes[node].hidden = hidden;
        if hidden {
            self.nodes[node]
                .attrs
                .insert("hidden".to_string(), String::new());
        } else {
            self.nodes[node].attrs.remove("hidden");
        }
    }

    pub fn set_text(&mut self, node: usize, value: &str) {
        self.nodes[node].text = value.to_string();
        self.nodes[node].children.clear();
    }

    pub fn text_content(&self, node: usize) -> String {
        let mut out = self.nodes[node].text.clone();
        for &child in &self.nodes[node].children {
            out.push_str(&self.text_content(child));
        }
        out
    }

    pub fn tag(&self, node: usize) -> &str {
        &self.nodes[node].tag
    }

    pub fn parent(&self, node: usize) -> Option<usize> {
        self.nodes[node].parent
    }

    pub fn children(&self, node: usize) -> Vec<usize> {
        self.nodes[node].children.clone()
    }

    pub fn next_element_sibling(&self, node: usize) -> Option<usize> {
        let parent = self.nodes[node].parent?;
        let children = &self.nodes[parent].children;
        let at = children.iter().position(|&id| id == node)?;
        children.get(at + 1).copied()
    }

    pub fn contains(&self, ancestor: usize, node: usize) -> bool {
        let mut cursor = Some(node);
        while let Some(id) = cursor {
            if id == ancestor {
                return true;
            }
            cursor = self.nodes[id].parent;
        }
        false
    }

    pub fn by_id(&self, id: &str) -> Option<usize> {
        self.nodes.iter().enumerate().find_map(|(index, node)| {
            if node.attrs.get("id").map(String::as_str) == Some(id)
                && self.contains(self.body, index)
            {
                Some(index)
            } else {
                None
            }
        })
    }

    pub fn query_all(&self, scope: usize, selector: &str) -> Vec<usize> {
        let mut out = Vec::new();
        for &child in &self.nodes[scope].children {
            if matches_selector(self, child, selector) {
                out.push(child);
            }
            out.extend(self.query_all(child, selector));
        }
        out
    }

    pub fn query(&self, scope: usize, selector: &str) -> Option<usize> {
        self.query_all(scope, selector).into_iter().next()
    }

    pub fn doc_query_all(&self, selector: &str) -> Vec<usize> {
        self.query_all(self.body, selector)
    }

    pub fn doc_query(&self, selector: &str) -> Option<usize> {
        self.query(self.body, selector)
    }

    pub fn closest(&self, node: usize, selector: &str) -> Option<usize> {
        let mut cursor = Some(node);
        while let Some(id) = cursor {
            if matches_selector(self, id, selector) {
                return Some(id);
            }
            cursor = self.nodes[id].parent;
        }
        None
    }

    pub fn focus(&mut self, node: usize) {
        self.active_element = Some(node);
    }

    pub fn click_node(&mut self, node: usize) {
        self.nodes[node].clicks += 1;
    }

    pub fn by_id_all(&self, id: &str) -> Vec<usize> {
        self.nodes
            .iter()
            .enumerate()
            .filter(|(index, node)| {
                node.attrs.get("id").map(String::as_str) == Some(id)
                    && self.contains(self.body, *index)
            })
            .map(|(index, _)| index)
            .collect()
    }

    pub fn one_id(&self, id: &str) -> usize {
        let nodes = self.by_id_all(id);
        assert_eq!(nodes.len(), 1, "#{id} must appear once, found {}", nodes.len());
        nodes[0]
    }
}

#[path = "html/part2.rs"]
mod part2;

pub use self::part2::matches_selector;
