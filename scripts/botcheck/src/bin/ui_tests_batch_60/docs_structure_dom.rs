use regex::Regex;
use serde_json::{json, Value};

const BLOCK_TAGS: &[&str] = &[
    "P", "H1", "H2", "H3", "H4", "H5", "H6", "LI", "BLOCKQUOTE", "PRE", "DIV",
    "TD", "TH", "FIGCAPTION", "DT", "DD",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Node {
    pub(crate) tag: Option<String>,
    pub(crate) attrs: Vec<(String, String)>,
    pub(crate) children: Vec<Node>,
    pub(crate) text: String,
}

impl Node {
    fn text(value: &str) -> Self {
        Self {
            tag: None,
            attrs: Vec::new(),
            children: Vec::new(),
            text: value.to_string(),
        }
    }

    fn is_text(&self) -> bool {
        self.tag.is_none()
    }

    fn is_element(&self) -> bool {
        self.tag.is_some()
    }

    fn tag_lower(&self) -> String {
        self.tag
            .as_deref()
            .unwrap_or("")
            .to_lowercase()
    }

    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    pub(crate) fn text_content(&self) -> String {
        if self.is_text() {
            return self.text.clone();
        }
        let mut out = String::new();
        for child in &self.children {
            out.push_str(&child.text_content());
        }
        out
    }

    pub(crate) fn serialize(&self) -> String {
        if self.is_text() {
            return self.text.clone();
        }
        let tag = self.tag.clone().unwrap_or_default();
        let mut out = format!("<{tag}");
        for (name, value) in &self.attrs {
            out.push_str(&format!(" {name}=\"{value}\""));
        }
        out.push('>');
        if tag == "br" {
            return out;
        }
        for child in &self.children {
            out.push_str(&child.serialize());
        }
        out.push_str(&format!("</{tag}>"));
        out
    }

    fn inner_html(&self) -> String {
        let mut out = String::new();
        for child in &self.children {
            out.push_str(&child.serialize());
        }
        out
    }
}

fn decode_entities(input: &str) -> String {
    input
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace("&times;", "×")
        .replace("&amp;", "&")
}

fn parse_attrs(raw: &str) -> Vec<(String, String)> {
    let pattern = Regex::new(
        r#"([A-Za-z_:][\w:.-]*)(?:\s*=\s*("([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?"#,
    )
    .unwrap_or_else(|error| { assert!(false, "attribute regex: {error:?}"); unreachable!() });
    let mut attrs = Vec::new();
    for capture in pattern.captures_iter(raw) {
        let name = capture
            .get(1)
            .map(|part| part.as_str().to_string())
            .unwrap_or_default();
        let value = capture
            .get(3)
            .or_else(|| capture.get(4))
            .or_else(|| capture.get(5))
            .map(|part| decode_entities(part.as_str()))
            .unwrap_or_default();
        if !name.is_empty() {
            attrs.push((name, value));
        }
    }
    attrs
}

struct HtmlParser<'a> {
    source: &'a str,
    pos: usize,
}

impl<'a> HtmlParser<'a> {
    fn new(source: &'a str) -> Self {
        Self { source, pos: 0 }
    }

    fn parse_children(&mut self, stop: Option<&str>) -> Vec<Node> {
        let mut out = Vec::new();
        while self.pos < self.source.len() {
            let rest = &self.source[self.pos..];
            if rest.starts_with("</") {
                let end = match rest.find('>') {
                    Some(index) => index + 1,
                    None => break,
                };
                let name = rest[2..end.saturating_sub(1)].trim().to_lowercase();
                self.pos += end;
                if stop == Some(name.as_str()) {
                    break;
                }
                continue;
            }
            if rest.starts_with('<') {
                let end = match rest.find('>') {
                    Some(index) => index + 1,
                    None => break,
                };
                let raw = &rest[1..end - 1];
                self.pos += end;
                let self_closing = raw.trim_end().ends_with('/');
                let content = raw.trim_end().trim_end_matches('/').trim();
                let mut parts = content.splitn(2, |c: char| c.is_whitespace());
                let tag = parts.next().unwrap_or("").to_lowercase();
                let attr_raw = parts.next().unwrap_or("").trim();
                if tag.is_empty() {
                    continue;
                }
                let attrs = parse_attrs(attr_raw);
                let void = matches!(tag.as_str(), "br" | "img" | "input" | "hr" | "meta" | "link");
                let children = if self_closing || void {
                    Vec::new()
                } else {
                    self.parse_children(Some(&tag))
                };
                out.push(Node {
                    tag: Some(tag),
                    attrs,
                    children,
                    text: String::new(),
                });
                continue;
            }
            let next = rest.find('<').unwrap_or(rest.len());
            if next > 0 {
                out.push(Node::text(&decode_entities(&rest[..next])));
            }
            self.pos += next;
        }
        out
    }
}

fn parse_fragment(html: &str) -> Vec<Node> {
    HtmlParser::new(html).parse_children(None)
}

pub(crate) fn root_with(html: &str) -> Node {
    Node {
        tag: Some("#root".to_string()),
        attrs: Vec::new(),
        children: parse_fragment(html),
        text: String::new(),
    }
}

pub(crate) fn snapshot(node: &Node) -> Value {
    let mut attrs = serde_json::Map::new();
    for (name, value) in &node.attrs {
        attrs.insert(name.clone(), Value::String(value.clone()));
    }
    json!({
        "tag": node.tag_lower(),
        "attrs": Value::Object(attrs),
        "html": node.inner_html(),
    })
}

pub(crate) fn build_node(value: &Value) -> Option<Node> {
    let tag = value.get("tag")?.as_str()?.to_lowercase();
    let attrs = value
        .get("attrs")
        .and_then(Value::as_object)
        .map(|map| {
            map.iter()
                .map(|(name, item)| {
                    (
                        name.clone(),
                        item.as_str().unwrap_or("").to_string(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let html = value.get("html").and_then(Value::as_str).unwrap_or("");
    Some(Node {
        tag: Some(tag),
        attrs,
        children: parse_fragment(html),
        text: String::new(),
    })
}

pub(crate) fn matches_snapshot(node: &Node, value: &Value) -> bool {
    let tag = value.get("tag").and_then(Value::as_str).unwrap_or("");
    if node.tag_lower() != tag.to_lowercase() {
        return false;
    }
    let html = value.get("html").and_then(Value::as_str).unwrap_or("");
    if node.inner_html() != html {
        return false;
    }
    let expected = value.get("attrs").and_then(Value::as_object);
    let expected_len = expected.map(|map| map.len()).unwrap_or(0);
    if node.attrs.len() != expected_len {
        return false;
    }
    if let Some(map) = expected {
        for (name, item) in map {
            let wanted = item.as_str().unwrap_or("");
            if node.attr(name) != Some(wanted) {
                return false;
            }
        }
    }
    true
}

pub(crate) fn node_at<'a>(root: &'a Node, path: &[usize]) -> Option<&'a Node> {
    let mut current = root;
    for index in path {
        current = current.children.get(*index)?;
    }
    Some(current)
}

pub(crate) fn replace_node_at(root: &mut Node, path: &[usize], replacement: Node) -> bool {
    let (last, parents) = match path.split_last() {
        Some(parts) => parts,
        None => return false,
    };
    let mut current = root;
    for index in parents {
        current = match current.children.get_mut(*index) {
            Some(node) => node,
            None => return false,
        };
    }
    match current.children.get_mut(*last) {
        Some(slot) => {
            *slot = replacement;
            true
        }
        None => false,
    }
}

pub(crate) fn insert_sibling(root: &mut Node, path: &[usize], after: bool, node: Node) -> bool {
    let (last, parents) = match path.split_last() {
        Some(parts) => parts,
        None => return false,
    };
    let mut current = root;
    for index in parents {
        current = match current.children.get_mut(*index) {
            Some(item) => item,
            None => return false,
        };
    }
    let at = if after { *last + 1 } else { *last };
    if at > current.children.len() {
        return false;
    }
    current.children.insert(at, node);
    true
}

pub(crate) fn sibling_path(root: &Node, path: &[usize], after: bool) -> Option<Vec<usize>> {
    let (last, parents) = path.split_last()?;
    let parent = node_at(root, parents)?;
    if after {
        for index in (*last + 1)..parent.children.len() {
            if parent.children[index].is_element() {
                let mut found = parents.to_vec();
                found.push(index);
                return Some(found);
            }
        }
        return None;
    }
    let mut index = *last;
    while index > 0 {
        index -= 1;
        if parent.children[index].is_element() {
            let mut found = parents.to_vec();
            found.push(index);
            return Some(found);
        }
    }
    None
}

fn collect_text_blocks(
    node: &Node,
    path: Vec<usize>,
    nearest: Option<Vec<usize>>,
    out: &mut Vec<(String, Option<Vec<usize>>)>,
) {
    if node.is_text() {
        out.push((node.text.clone(), nearest));
        return;
    }
    let is_block = node
        .tag
        .as_deref()
        .map(|tag| BLOCK_TAGS.contains(&tag.to_uppercase().as_str()))
        .unwrap_or(false);
    let next = if is_block { Some(path.clone()) } else { nearest };
    for (index, child) in node.children.iter().enumerate() {
        let mut child_path = path.clone();
        child_path.push(index);
        collect_text_blocks(child, child_path, next.clone(), out);
    }
}

pub(crate) fn block_for(root: &Node, offset: usize, strict: bool) -> Option<Vec<usize>> {
    let mut entries = Vec::new();
    collect_text_blocks(root, Vec::new(), None, &mut entries);
    let mut seen = 0usize;
    for (text, block) in entries {
        let length = text.len();
        let inside = if strict {
            offset < seen + length
        } else {
            offset < seen + length || (offset == seen + length && length > 0)
        };
        if inside {
            return block;
        }
        seen += length;
    }
    None
}

