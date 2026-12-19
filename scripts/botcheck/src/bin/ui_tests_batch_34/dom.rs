use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default)]
pub struct Rect {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub fn new(left: f64, right: f64, top: f64, bottom: f64) -> Self {
        Self { left, right, top, bottom, width: right - left, height: bottom - top }
    }
}

#[derive(Clone, Debug)]
pub struct Node {
    pub tag: String,
    pub id: String,
    pub classes: Vec<String>,
    pub attrs: BTreeMap<String, String>,
    pub children: Vec<usize>,
    pub parent: Option<usize>,
    pub text: String,
    pub hidden: bool,
    pub disabled: bool,
    pub tab_index: i32,
    pub value: String,
    pub rect: Rect,
    pub scroll_width: f64,
    pub client_width: f64,
    pub checked: bool,
    pub inner_html: String,
    pub clicks: usize,
}

pub struct Dom {
    pub nodes: Vec<Node>,
    pub html: usize,
    pub body: usize,
    pub active_element: Option<usize>,
}

impl Dom {
    pub fn new() -> Self {
        let html = 0;
        let body = 1;
        let nodes = vec![
            Node {
                tag: "html".into(), id: String::new(), classes: Vec::new(), attrs: BTreeMap::new(),
                children: vec![body], parent: None, text: String::new(), hidden: false, disabled: false,
                tab_index: 0, value: String::new(), rect: Rect::default(), scroll_width: 0.0,
                client_width: 0.0, checked: false, inner_html: String::new(), clicks: 0,
            },
            Node {
                tag: "body".into(), id: String::new(), classes: Vec::new(), attrs: BTreeMap::new(),
                children: Vec::new(), parent: Some(html), text: String::new(), hidden: false, disabled: false,
                tab_index: 0, value: String::new(), rect: Rect::default(), scroll_width: 0.0,
                client_width: 0.0, checked: false, inner_html: String::new(), clicks: 0,
            },
        ];
        Self { nodes, html, body, active_element: None }
    }

    pub fn create(&mut self, tag: &str) -> usize {
        let id = self.nodes.len();
        self.nodes.push(Node {
            tag: tag.to_ascii_lowercase(), id: String::new(), classes: Vec::new(), attrs: BTreeMap::new(),
            children: Vec::new(), parent: None, text: String::new(), hidden: false, disabled: false,
            tab_index: 0, value: String::new(), rect: Rect::default(), scroll_width: 0.0,
            client_width: 0.0, checked: false, inner_html: String::new(), clicks: 0,
        });
        id
    }

    pub fn append(&mut self, parent: usize, child: usize) {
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
        let pos = reference.and_then(|reference| self.nodes[parent].children.iter().position(|&id| id == reference));
        match pos {
            Some(index) => self.nodes[parent].children.insert(index, child),
            None => self.nodes[parent].children.push(child),
        }
    }

    pub fn remove(&mut self, parent: usize, child: usize) {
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

    pub fn set_class_name(&mut self, el: usize, value: &str) {
        self.nodes[el].classes = value.split_whitespace().map(|s| s.to_string()).collect();
    }

    pub fn class_name(&self, el: usize) -> String {
        self.nodes[el].classes.join(" ")
    }

    pub fn has_class(&self, el: usize, name: &str) -> bool {
        self.nodes[el].classes.iter().any(|item| item == name)
    }

    pub fn add_class(&mut self, el: usize, name: &str) {
        if !self.has_class(el, name) {
            self.nodes[el].classes.push(name.to_string());
        }
    }

    pub fn remove_class(&mut self, el: usize, name: &str) {
        self.nodes[el].classes.retain(|item| item != name);
    }

    pub fn toggle_class(&mut self, el: usize, name: &str, force: Option<bool>) {
        let on = force.unwrap_or_else(|| !self.has_class(el, name));
        if on {
            self.add_class(el, name);
        } else {
            self.remove_class(el, name);
        }
    }

    pub fn set_id(&mut self, el: usize, value: &str) {
        self.nodes[el].id = value.to_string();
        self.nodes[el].attrs.insert("id".into(), value.to_string());
    }

    pub fn set_attr(&mut self, el: usize, name: &str, value: &str) {
        let key = name.to_ascii_lowercase();
        if key == "id" {
            self.set_id(el, value);
            return;
        }
        if key == "class" {
            self.set_class_name(el, value);
        }
        self.nodes[el].attrs.insert(key, value.to_string());
    }

    pub fn attr(&self, el: usize, name: &str) -> Option<&str> {
        self.nodes[el].attrs.get(&name.to_ascii_lowercase()).map(|value| value.as_str())
    }

    pub fn has_attr(&self, el: usize, name: &str) -> bool {
        self.nodes[el].attrs.contains_key(&name.to_ascii_lowercase())
    }

    pub fn remove_attr(&mut self, el: usize, name: &str) {
        let key = name.to_ascii_lowercase();
        self.nodes[el].attrs.remove(&key);
        if key == "id" {
            self.nodes[el].id.clear();
        }
    }

    pub fn set_text(&mut self, el: usize, value: &str) {
        self.nodes[el].text = value.to_string();
        self.nodes[el].children.clear();
    }

    pub fn text_content(&self, el: usize) -> String {
        let mut out = self.nodes[el].text.clone();
        for &child in &self.nodes[el].children {
            out.push_str(&self.text_content(child));
        }
        out
    }

    pub fn children_with_class(&self, parent: usize, class: &str) -> Vec<usize> {
        self.nodes[parent]
            .children
            .iter()
            .copied()
            .filter(|&child| self.has_class(child, class))
            .collect()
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

    pub fn doc_query(&self, selector: &str) -> Option<usize> {
        self.query(self.body, selector)
    }

    pub fn doc_query_all(&self, selector: &str) -> Vec<usize> {
        self.query_all(self.body, selector)
    }

    pub fn by_id(&self, id: &str) -> Option<usize> {
        self.nodes.iter().position(|node| node.id == id)
    }

    pub fn focus(&mut self, el: usize) {
        self.active_element = Some(el);
    }

    pub fn click(&mut self, el: usize) {
        self.nodes[el].clicks += 1;
    }
}

fn matches_selector(dom: &Dom, el: usize, selector: &str) -> bool {
    selector.split(',').any(|part| matches_complex(dom, el, part.trim()))
}

fn matches_complex(dom: &Dom, el: usize, selector: &str) -> bool {
    let tokens: Vec<&str> = selector.split_whitespace().filter(|t| !t.is_empty()).collect();
    if tokens.is_empty() {
        return false;
    }
    let last = tokens.len() - 1;
    if !matches_compound(dom, el, tokens[last]) {
        return false;
    }
    let mut node = dom.nodes[el].parent;
    let mut index = last;
    while index > 0 {
        index -= 1;
        let mut current = node;
        while let Some(id) = current {
            if matches_compound(dom, id, tokens[index]) {
                break;
            }
            current = dom.nodes[id].parent;
        }
        match current {
            Some(id) => node = dom.nodes[id].parent,
            None => return false,
        }
    }
    true
}

fn matches_compound(dom: &Dom, el: usize, compound: &str) -> bool {
    let bytes = compound.as_bytes();
    let mut i = 0;
    if i < bytes.len() && (bytes[i] as char).is_ascii_alphabetic() {
        let start = i;
        while i < bytes.len() && ((bytes[i] as char).is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b'_') {
            i += 1;
        }
        if dom.nodes[el].tag != compound[start..i].to_ascii_lowercase() {
            return false;
        }
    }
    while i < bytes.len() {
        match bytes[i] as char {
            '.' => {
                let start = i + 1;
                i = start;
                while i < bytes.len() && ((bytes[i] as char).is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b'_') {
                    i += 1;
                }
                let name = &compound[start..i];
                if !dom.has_class(el, name) {
                    return false;
                }
            }
            '#' => {
                let start = i + 1;
                i = start;
                while i < bytes.len() && ((bytes[i] as char).is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b'_') {
                    i += 1;
                }
                if dom.nodes[el].id != &compound[start..i] {
                    return false;
                }
            }
            '[' => {
                let end = match compound[i..].find(']') {
                    Some(offset) => i + offset,
                    None => return false,
                };
                let body = &compound[i + 1..end];
                i = end + 1;
                let (name, op, value) = if let Some(pos) = body.find('^') {
                    if body[pos..].starts_with("^=") {
                        (&body[..pos], Some("^="), Some(&body[pos + 2..]))
                    } else {
                        (body, None, None)
                    }
                } else if let Some(pos) = body.find('=') {
                    (&body[..pos], Some("="), Some(&body[pos + 1..]))
                } else {
                    (body, None, None)
                };
                let attr = dom.attr(el, name.trim());
                match attr {
                    None => return false,
                    Some(actual) if op == Some("=") => {
                        let expected = value.unwrap_or("").trim_matches(|c| c == '"' || c == '\'');
                        if actual != expected {
                            return false;
                        }
                    }
                    Some(actual) if op == Some("^=") => {
                        let expected = value.unwrap_or("").trim_matches(|c| c == '"' || c == '\'');
                        if !actual.starts_with(expected) {
                            return false;
                        }
                    }
                    Some(_) => {}
                }
            }
            _ => return false,
        }
    }
    true
}
