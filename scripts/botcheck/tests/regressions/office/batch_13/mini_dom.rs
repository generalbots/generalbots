use std::collections::HashMap;

pub type NodeId = usize;

#[derive(Clone, Debug)]
pub struct Node {
    pub tag: String,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub attrs: HashMap<String, String>,
    pub style: HashMap<String, String>,
    pub text: Option<String>,
}

impl Node {
    fn new(tag: &str) -> Self {
        Self {
            tag: tag.to_lowercase(),
            parent: None,
            children: Vec::new(),
            attrs: HashMap::new(),
            style: HashMap::new(),
            text: None,
        }
    }
}

#[derive(Clone, Debug)]
struct SimpleSelector {
    tag: Option<String>,
    classes: Vec<String>,
    attrs: Vec<(String, Option<String>)>,
}

fn parse_selector(selector: &str) -> SimpleSelector {
    let mut out = SimpleSelector {
        tag: None,
        classes: Vec::new(),
        attrs: Vec::new(),
    };
    let chars: Vec<char> = selector.trim().chars().collect();
    let mut i = 0;
    if i < chars.len() && chars[i].is_ascii_alphabetic() {
        let start = i;
        while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '-' || chars[i] == '_') {
            i += 1;
        }
        out.tag = Some(chars[start..i].iter().copied().collect::<String>().to_lowercase());
    }
    while i < chars.len() {
        match chars[i] {
            '.' => {
                i += 1;
                let start = i;
                while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '-' || chars[i] == '_') {
                    i += 1;
                }
                out.classes.push(chars[start..i].iter().copied().collect());
            }
            '[' => {
                i += 1;
                let mut body = String::new();
                while i < chars.len() && chars[i] != ']' {
                    body.push(chars[i]);
                    i += 1;
                }
                if i < chars.len() {
                    i += 1;
                }
                if let Some(eq) = body.find('=') {
                    let name = body[..eq].trim().to_lowercase();
                    let mut value = body[eq + 1..].trim().to_string();
                    if value.len() >= 2
                        && ((value.starts_with('"') && value.ends_with('"'))
                            || (value.starts_with('\'') && value.ends_with('\'')))
                    {
                        value = value[1..value.len() - 1].to_string();
                    }
                    out.attrs.push((name, Some(value)));
                } else if !body.trim().is_empty() {
                    out.attrs.push((body.trim().to_lowercase(), None));
                }
            }
            _ => i += 1,
        }
    }
    out
}

pub struct Dom {
    pub nodes: Vec<Node>,
    pub body: NodeId,
    pub active_element: Option<NodeId>,
}

impl Dom {
    pub fn new() -> Self {
        let mut nodes = Vec::new();
        let html: NodeId = 0;
        nodes.push(Node::new("html"));
        let body: NodeId = 1;
        nodes.push(Node::new("body"));
        nodes[html].children.push(body);
        nodes[body].parent = Some(html);
        Self {
            nodes,
            body,
            active_element: None,
        }
    }

    pub fn create(&mut self, tag: &str) -> NodeId {
        let id = self.nodes.len();
        self.nodes.push(Node::new(tag));
        id
    }

    pub fn set_attr(&mut self, id: NodeId, name: &str, value: &str) {
        self.nodes[id]
            .attrs
            .insert(name.to_lowercase(), value.to_string());
    }

    pub fn get_attr(&self, id: NodeId, name: &str) -> Option<&str> {
        self.nodes[id]
            .attrs
            .get(&name.to_lowercase())
            .map(String::as_str)
    }

    pub fn set_class(&mut self, id: NodeId, class: &str) {
        self.set_attr(id, "class", class);
    }

    pub fn class_list(&self, id: NodeId) -> Vec<&str> {
        self.get_attr(id, "class")
            .unwrap_or("")
            .split_whitespace()
            .collect()
    }

    pub fn has_class(&self, id: NodeId, class: &str) -> bool {
        self.class_list(id).iter().any(|c| *c == class)
    }

    pub fn set_text(&mut self, id: NodeId, text: &str) {
        let old_children = std::mem::take(&mut self.nodes[id].children);
        for child in old_children {
            self.nodes[child].parent = None;
        }
        self.nodes[id].text = Some(text.to_string());
    }

    pub fn text_content(&self, id: NodeId) -> String {
        if let Some(text) = &self.nodes[id].text {
            return text.clone();
        }
        self.nodes[id]
            .children
            .iter()
            .map(|child| self.text_content(*child))
            .collect::<Vec<_>>()
            .join("")
    }

    pub fn append_child(&mut self, parent: NodeId, child: NodeId) {
        if let Some(old_parent) = self.nodes[child].parent {
            self.nodes[old_parent].children.retain(|c| *c != child);
        }
        self.nodes[child].parent = Some(parent);
        self.nodes[parent].children.push(child);
        self.nodes[parent].text = None;
    }

    pub fn remove(&mut self, id: NodeId) {
        if let Some(parent) = self.nodes[id].parent {
            self.nodes[parent].children.retain(|c| *c != id);
        }
        self.nodes[id].parent = None;
    }

    pub fn contains(&self, ancestor: NodeId, node: NodeId) -> bool {
        let mut cursor = Some(node);
        while let Some(id) = cursor {
            if id == ancestor {
                return true;
            }
            cursor = self.nodes[id].parent;
        }
        false
    }

    fn matches(&self, id: NodeId, sel: &SimpleSelector) -> bool {
        let node = &self.nodes[id];
        if let Some(tag) = &sel.tag {
            if &node.tag != tag {
                return false;
            }
        }
        for class in &sel.classes {
            if !self.has_class(id, class) {
                return false;
            }
        }
        for (name, expected) in &sel.attrs {
            match self.get_attr(id, name) {
                None => return false,
                Some(actual) => {
                    if let Some(expected) = expected {
                        if actual != expected.as_str() {
                            return false;
                        }
                    }
                }
            }
        }
        true
    }

    fn collect_matches(&self, root: NodeId, sel: &SimpleSelector, out: &mut Vec<NodeId>) {
        for child in &self.nodes[root].children {
            if self.matches(*child, sel) {
                out.push(*child);
            }
            self.collect_matches(*child, sel, out);
        }
    }

    pub fn query_all(&self, root: NodeId, selector: &str) -> Vec<NodeId> {
        let sel = parse_selector(selector);
        let mut out = Vec::new();
        self.collect_matches(root, &sel, &mut out);
        out
    }

    pub fn query(&self, root: NodeId, selector: &str) -> Option<NodeId> {
        self.query_all(root, selector).into_iter().next()
    }

    pub fn closest(&self, id: NodeId, selector: &str) -> Option<NodeId> {
        let sel = parse_selector(selector);
        let mut cursor = Some(id);
        while let Some(node) = cursor {
            if self.matches(node, &sel) {
                return Some(node);
            }
            cursor = self.nodes[node].parent;
        }
        None
    }

    pub fn focus(&mut self, id: NodeId) {
        self.active_element = Some(id);
    }
}
