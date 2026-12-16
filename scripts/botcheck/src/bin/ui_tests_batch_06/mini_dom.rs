use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct Node {
    pub tag: String,
    pub text: String,
    pub attrs: BTreeMap<String, String>,
    pub children: Vec<usize>,
    pub parent: Option<usize>,
    pub value: String,
}

pub struct Document {
    pub nodes: Vec<Node>,
    pub body: usize,
}

impl Document {
    pub fn new() -> Self {
        let body = Node {
            tag: "body".into(),
            text: String::new(),
            attrs: BTreeMap::new(),
            children: Vec::new(),
            parent: None,
            value: String::new(),
        };
        Self { nodes: vec![body], body: 0 }
    }

    pub fn tag(&self, idx: usize) -> &str {
        &self.nodes[idx].tag
    }

    pub fn parent(&self, idx: usize) -> Option<usize> {
        self.nodes[idx].parent
    }

    pub fn get_attr(&self, idx: usize, name: &str) -> Option<String> {
        self.nodes[idx].attrs.get(name).cloned()
    }

    pub fn has_attr(&self, idx: usize, name: &str) -> bool {
        self.nodes[idx].attrs.contains_key(name)
    }

    pub fn set_attr(&mut self, idx: usize, name: &str, value: &str) {
        self.nodes[idx].attrs.insert(name.to_string(), value.to_string());
        if name == "value" {
            self.nodes[idx].value = value.to_string();
        }
    }

    pub fn id(&self, idx: usize) -> String {
        self.get_attr(idx, "id").unwrap_or_default()
    }

    pub fn class_contains(&self, idx: usize, class: &str) -> bool {
        self.get_attr(idx, "class")
            .map(|raw| raw.split_whitespace().any(|name| name == class))
            .unwrap_or(false)
    }

    pub fn value(&self, idx: usize) -> &str {
        &self.nodes[idx].value
    }

    pub fn set_value(&mut self, idx: usize, value: &str) {
        self.nodes[idx].value = value.to_string();
    }

    pub fn is_disabled(&self, idx: usize) -> bool {
        self.has_attr(idx, "disabled")
    }

    pub fn is_hidden(&self, idx: usize) -> bool {
        self.has_attr(idx, "hidden")
    }

    pub fn is_required(&self, idx: usize) -> bool {
        self.has_attr(idx, "required")
    }

    pub fn create_element(&mut self, tag: &str) -> usize {
        self.nodes.push(Node {
            tag: tag.to_string(),
            text: String::new(),
            attrs: BTreeMap::new(),
            children: Vec::new(),
            parent: None,
            value: String::new(),
        });
        self.nodes.len() - 1
    }

    fn create_text(&mut self, text: &str) -> usize {
        self.nodes.push(Node {
            tag: "#text".into(),
            text: text.to_string(),
            attrs: BTreeMap::new(),
            children: Vec::new(),
            parent: None,
            value: String::new(),
        });
        self.nodes.len() - 1
    }

    pub fn append_child(&mut self, parent: usize, child: usize) {
        if let Some(old) = self.nodes[child].parent {
            if let Some(pos) = self.nodes[old].children.iter().position(|node| *node == child) {
                self.nodes[old].children.remove(pos);
            }
        }
        self.nodes[child].parent = Some(parent);
        self.nodes[parent].children.push(child);
    }

    pub fn insert_before(&mut self, parent: usize, child: usize, reference: usize) {
        if let Some(old) = self.nodes[child].parent {
            if let Some(pos) = self.nodes[old].children.iter().position(|node| *node == child) {
                self.nodes[old].children.remove(pos);
            }
        }
        self.nodes[child].parent = Some(parent);
        if let Some(pos) = self.nodes[parent].children.iter().position(|node| *node == reference) {
            self.nodes[parent].children.insert(pos, child);
        } else {
            self.nodes[parent].children.push(child);
        }
    }

    pub fn text_content(&self, idx: usize) -> String {
        let node = &self.nodes[idx];
        if node.tag == "#text" {
            return node.text.clone();
        }
        let mut out = String::new();
        for child in &node.children {
            out.push_str(&self.text_content(*child));
        }
        out
    }

    pub fn text_of(&self, idx: usize) -> String {
        self.text_content(idx).split_whitespace().collect::<Vec<_>>().join(" ")
    }

    pub fn set_text_content(&mut self, idx: usize, value: &str) {
        for child in self.nodes[idx].children.clone() {
            self.nodes[child].parent = None;
        }
        self.nodes[idx].children.clear();
        self.nodes[idx].text.clear();
        if !value.is_empty() {
            let text = self.create_text(value);
            self.append_child(idx, text);
        }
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

    pub fn find_by_id(&self, id: &str) -> Option<usize> {
        for (idx, node) in self.nodes.iter().enumerate() {
            if node.tag != "#text" && node.attrs.get("id").map(String::as_str) == Some(id) {
                return Some(idx);
            }
        }
        None
    }

    fn decode(text: &str) -> String {
        text.replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&#39;", "'")
            .replace("&amp;", "&")
    }

    fn parse_tag_end(raw: &str) -> Option<usize> {
        let mut quoted: Option<char> = None;
        for (index, ch) in raw.char_indices() {
            match quoted {
                Some(quote) => {
                    if ch == quote {
                        quoted = None;
                    }
                }
                None => {
                    if ch == '"' || ch == '\'' {
                        quoted = Some(ch);
                    } else if ch == '>' {
                        return Some(index);
                    }
                }
            }
        }
        None
    }

    fn parse_attributes(&self, raw: &str) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        let pattern = match regex::Regex::new(
            "([^\\s=/>]+)(?:\\s*=\\s*(?:\"([^\"]*)\"|'([^']*)'|([^\\s>]+)))?",
        ) {
            Ok(re) => re,
            Err(_) => return out,
        };
        for cap in pattern.captures_iter(raw) {
            let name = match cap.get(1) {
                Some(value) => value.as_str().to_lowercase(),
                None => continue,
            };
            if name == "/" || name.is_empty() {
                continue;
            }
            let value = cap
                .get(2)
                .or_else(|| cap.get(3))
                .or_else(|| cap.get(4))
                .map(|value| Self::decode(value.as_str()))
                .unwrap_or_default();
            out.insert(name, value);
        }
        out
    }

    pub fn parse_into(&mut self, parent: usize, html: &str) {
        let bytes = html.as_bytes();
        let mut stack = vec![parent];
        let mut index = 0;
        while index < bytes.len() {
            let rest = &html[index..];
            if rest.starts_with("<!--") {
                match rest.find("-->") {
                    Some(end) => index += end + 3,
                    None => break,
                }
                continue;
            }
            if rest.starts_with('<') {
                if rest.starts_with("</") {
                    match rest.find('>') {
                        Some(end) => {
                            if stack.len() > 1 {
                                stack.pop();
                            }
                            index += end + 1;
                        }
                        None => break,
                    }
                    continue;
                }
                let Some(end) = Self::parse_tag_end(rest) else { break };
                let inner = &rest[1..end];
                let trimmed = inner.trim();
                let self_closing = trimmed.ends_with('/');
                let body = if self_closing { &trimmed[..trimmed.len() - 1] } else { trimmed };
                let mut split_at = body.len();
                for (pos, ch) in body.char_indices() {
                    if ch.is_whitespace() {
                        split_at = pos;
                        break;
                    }
                }
                let tag = body[..split_at].to_lowercase();
                let attrs = self.parse_attributes(&body[split_at..]);
                let element = self.create_element(&tag);
                self.nodes[element].attrs = attrs;
                if let Some(value) = self.nodes[element].attrs.get("value") {
                    let value = value.clone();
                    self.nodes[element].value = value.clone();
                }
                if let Some(current) = stack.last().copied() {
                    self.append_child(current, element);
                }
                let void = matches!(
                    tag.as_str(),
                    "area" | "base" | "br" | "col" | "embed" | "hr" | "img" | "input" | "link"
                        | "meta" | "param" | "source" | "track" | "wbr"
                );
                if !void && !self_closing {
                    stack.push(element);
                }
                index += end + 1;
            } else {
                let next = rest.find('<').unwrap_or(rest.len());
                let text = Self::decode(&rest[..next]);
                let node = self.create_text(&text);
                if let Some(current) = stack.last().copied() {
                    self.append_child(current, node);
                }
                index += next;
            }
        }
    }

    pub fn set_body_html(&mut self, html: &str) {
        for child in self.nodes[self.body].children.clone() {
            self.nodes[child].parent = None;
        }
        self.nodes[self.body].children.clear();
        self.nodes[self.body].text.clear();
        self.parse_into(self.body, html);
    }
}

