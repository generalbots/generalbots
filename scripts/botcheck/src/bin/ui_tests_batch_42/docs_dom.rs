use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Debug, Default)]
pub struct DomNode {
    pub tag: Option<String>,
    pub attrs: BTreeMap<String, String>,
    pub text: String,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
}

#[derive(Default, Debug)]
pub struct Dom {
    pub nodes: Vec<DomNode>,
}

fn is_void(tag: &str) -> bool {
    matches!(tag, "img" | "br" | "hr" | "input" | "meta" | "link")
}

impl Dom {
    pub fn alloc(&mut self, tag: Option<&str>) -> usize {
        self.nodes.push(DomNode {
            tag: tag.map(str::to_string),
            ..DomNode::default()
        });
        self.nodes.len() - 1
    }

    fn attach(&mut self, parent: usize, child: usize) {
        self.nodes[child].parent = Some(parent);
        self.nodes[parent].children.push(child);
    }

    pub fn new_article(&mut self, doc_id: &str, html: &str) -> usize {
        let root = self.alloc(Some("article"));
        self.nodes[root]
            .attrs
            .insert("contenteditable".into(), "true".into());
        self.nodes[root]
            .attrs
            .insert("data-doc-id".into(), doc_id.to_string());
        self.set_inner_html(root, html);
        root
    }

    pub fn doc_id(&self, root: usize) -> String {
        self.nodes[root]
            .attrs
            .get("data-doc-id")
            .cloned()
            .unwrap_or_default()
    }

    pub fn set_doc_id(&mut self, root: usize, doc_id: &str) {
        self.nodes[root]
            .attrs
            .insert("data-doc-id".into(), doc_id.to_string());
    }

    pub fn set_inner_html(&mut self, root: usize, html: &str) {
        let old = std::mem::take(&mut self.nodes[root].children);
        for child in old {
            self.nodes[child].parent = None;
        }
        self.parse_into(root, html);
    }

    pub fn inner_html(&self, root: usize) -> String {
        let mut out = String::new();
        for child in &self.nodes[root].children {
            self.render_node(*child, &mut out);
        }
        out
    }

    fn render_node(&self, id: usize, out: &mut String) {
        let node = &self.nodes[id];
        match &node.tag {
            None => out.push_str(&node.text),
            Some(tag) => {
                out.push('<');
                out.push_str(tag);
                for (name, value) in &node.attrs {
                    if name == "contenteditable" || name == "data-doc-id" {
                        continue;
                    }
                    out.push(' ');
                    out.push_str(name);
                    out.push_str("=\"");
                    out.push_str(value);
                    out.push('"');
                }
                out.push('>');
                if is_void(tag) {
                    return;
                }
                for child in &node.children {
                    self.render_node(*child, out);
                }
                out.push_str("</");
                out.push_str(tag);
                out.push('>');
            }
        }
    }

    fn parse_into(&mut self, root: usize, html: &str) {
        let mut stack = vec![root];
        let bytes = html.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            if bytes[i] == b'<' {
                if let Some(close) = html[i..].find('>') {
                    let end = i + close;
                    let inside = html[i + 1..end].trim();
                    if inside.starts_with('/') {
                        if stack.len() > 1 {
                            stack.pop();
                        }
                    } else if !inside.starts_with('!') {
                        let (tag, attrs, self_close) = parse_tag(inside);
                        let node = self.alloc(Some(&tag));
                        self.nodes[node].attrs = attrs;
                        let parent = *stack.last().unwrap_or(&root);
                        self.attach(parent, node);
                        if !self_close && !is_void(&tag) {
                            stack.push(node);
                        }
                    }
                    i = end + 1;
                    continue;
                }
            }
            let next = html[i..].find('<').map_or(bytes.len(), |p| i + p);
            if next > i {
                let text = &html[i..next];
                let node = self.alloc(None);
                self.nodes[node].text = text.to_string();
                let parent = *stack.last().unwrap_or(&root);
                self.attach(parent, node);
            }
            i = next;
        }
    }

    pub fn text_content(&self, id: usize) -> String {
        match &self.nodes[id].tag {
            None => self.nodes[id].text.clone(),
            Some(_) => {
                let mut out = String::new();
                for child in &self.nodes[id].children {
                    out.push_str(&self.text_content(*child));
                }
                out
            }
        }
    }

    pub fn text_nodes(&self, root: usize) -> Vec<usize> {
        let mut out = Vec::new();
        self.collect_text(root, &mut out);
        out
    }

    fn collect_text(&self, id: usize, out: &mut Vec<usize>) {
        for child in &self.nodes[id].children {
            if self.nodes[*child].tag.is_none() {
                out.push(*child);
            } else {
                self.collect_text(*child, out);
            }
        }
    }

    pub fn descendants(&self, root: usize) -> Vec<usize> {
        let mut out = Vec::new();
        self.collect_desc(root, &mut out);
        out
    }

    fn collect_desc(&self, id: usize, out: &mut Vec<usize>) {
        for child in &self.nodes[id].children {
            out.push(*child);
            self.collect_desc(*child, out);
        }
    }

    pub fn contains(&self, ancestor: usize, node: usize) -> bool {
        let mut current = self.nodes[node].parent;
        while let Some(id) = current {
            if id == ancestor {
                return true;
            }
            current = self.nodes[id].parent;
        }
        false
    }

    pub fn clone_subtree(&mut self, id: usize, map: &mut HashMap<usize, usize>) -> usize {
        let source = self.nodes[id].clone();
        self.nodes.push(DomNode {
            tag: source.tag.clone(),
            attrs: source.attrs,
            text: source.text,
            parent: None,
            children: Vec::new(),
        });
        let copy = self.nodes.len() - 1;
        map.insert(id, copy);
        let mut children = Vec::new();
        for child in source.children {
            children.push(self.clone_subtree(child, map));
        }
        self.nodes[copy].children = children.clone();
        for child in children {
            self.nodes[child].parent = Some(copy);
        }
        copy
    }
}

fn parse_tag(inside: &str) -> (String, BTreeMap<String, String>, bool) {
    let self_close = inside.ends_with('/');
    let body = inside.trim_end_matches('/').trim();
    let mut parts = body.splitn(2, |c: char| c.is_whitespace());
    let tag = parts.next().unwrap_or("").to_ascii_lowercase();
    let rest = parts.next().unwrap_or("");
    let mut attrs = BTreeMap::new();
    let chars: Vec<char> = rest.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        let start = i;
        while i < chars.len() && !chars[i].is_whitespace() && chars[i] != '=' {
            i += 1;
        }
        if start == i {
            i += 1;
            continue;
        }
        let name: String = chars[start..i].iter().collect();
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        let mut value = String::new();
        if i < chars.len() && chars[i] == '=' {
            i += 1;
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
            if i < chars.len() && (chars[i] == '"' || chars[i] == '\'') {
                let quote = chars[i];
                i += 1;
                while i < chars.len() && chars[i] != quote {
                    value.push(chars[i]);
                    i += 1;
                }
                i += 1;
            } else {
                while i < chars.len() && !chars[i].is_whitespace() {
                    value.push(chars[i]);
                    i += 1;
                }
            }
        }
        attrs.insert(name.to_ascii_lowercase(), value);
    }
    (tag, attrs, self_close)
}
