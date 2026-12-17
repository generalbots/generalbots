//! Shared file, CSS, HTML-DOM and encoding helpers for the batch-18 UI ports.

use regex::Regex;
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub fn compiled_regex(pattern: &str, label: &str) -> Regex {
    match Regex::new(pattern) {
        Ok(regex) => regex,
        Err(error) => {
            assert!(false, "{label}: invalid regex {pattern}: {error}");
            Regex::new("a^").unwrap_or_else(|_| loop {})
        }
    }
}

pub fn repo_root() -> PathBuf {
    if let Ok(root) = env::var("GB_ROOT") {
        if !root.is_empty() {
            return PathBuf::from(root);
        }
    }
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn load(relative: &str) -> String {
    let path = repo_root().join(relative);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "could not read {}: {error}", path.display());
            String::new()
        }
    }
}

pub fn list_dir(relative: &str) -> Vec<String> {
    let path = repo_root().join(relative);
    let mut names: Vec<String> = match fs::read_dir(&path) {
        Ok(entries) => entries
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect(),
        Err(error) => {
            assert!(false, "could not list {}: {error}", path.display());
            Vec::new()
        }
    };
    names.sort();
    names
}

pub fn escape_html(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub fn encode_uri_component(input: &str) -> String {
    let mut out = String::new();
    for byte in input.as_bytes() {
        let ch = *byte as char;
        if ch.is_ascii_alphanumeric() || "-_.!~*'()".contains(ch) {
            out.push(ch);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub fn css_declarations(css: &str, selector: &str) -> String {
    let comments = compiled_regex(r"(?s)/\*.*?\*/", "comment regex");
    let source = comments.replace_all(css, "");
    let rule = compiled_regex(r"(?s)([^{}]+)\{([^{}]*)\}", "rule regex");
    let mut found = Vec::new();
    for capture in rule.captures_iter(&source) {
        let selectors: Vec<&str> = capture[1].split(',').map(str::trim).collect();
        if selectors.contains(&selector) {
            found.push(capture[2].to_string());
        }
    }
    found.join("\n")
}

pub fn css_declarations_first(css: &str, selector: &str) -> String {
    let pattern = format!(r"{}\s*\{{([^}}]*)\}}", regex::escape(selector));
    let regex = compiled_regex(&pattern, "selector regex");
    match regex.captures(css) {
        Some(capture) => capture[1]
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" "),
        None => String::new(),
    }
}

pub fn has_decl(decls: &str, property: &str, value: &str) -> bool {
    let pattern = format!(r"{property}\s*:\s*{value}");
    Regex::new(&pattern)
        .map(|regex| regex.is_match(decls))
        .unwrap_or(false)
}

fn unescape_js_single(value: &str) -> String {
    value.replace("\\'", "'").replace("\\\\", "\\")
}

/// Extracts the single-quoted HTML lines of `var rail = [...]` / `var guide = [...]`.
pub fn extract_js_array(source: &str, marker: &str) -> String {
    let Some(marker_at) = source.find(marker) else {
        assert!(false, "layout marker missing: {marker}");
        return String::new();
    };
    let start = marker_at + marker.len();
    let rest = &source[start..];
    let Some(end) = rest.find("].join(") else {
        assert!(false, "layout array terminator missing after {marker}");
        return String::new();
    };
    let body = &rest[..end];
    let line = compiled_regex(r"(?m)^\s*'((?:\\.|[^'])*)',?\s*$", "js string line");
    let parts: Vec<String> = line
        .captures_iter(body)
        .map(|capture| unescape_js_single(&capture[1]))
        .collect();
    parts.join("\n")
}

pub fn layout_markup() -> String {
    let source = load("botui/ui/suite/mail/mail-layout.js");
    let rail = extract_js_array(&source, "var rail = [");
    let guide = extract_js_array(&source, "var guide = [");
    format!("{rail}\n{guide}")
}

#[derive(Debug, Clone)]
pub struct Node {
    pub tag: String,
    pub attrs: BTreeMap<String, String>,
    pub classes: Vec<String>,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
}

#[derive(Debug, Clone)]
pub struct Dom {
    pub nodes: Vec<Node>,
    pub roots: Vec<usize>,
    pub active: Option<usize>,
}

fn is_void(tag: &str) -> bool {
    matches!(
        tag,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
            | "line"
            | "circle"
            | "path"
            | "rect"
            | "polyline"
            | "polygon"
            | "stop"
            | "ellipse"
            | "use"
    )
}

fn decode_attr(value: &str) -> String {
    value
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

fn parse_attrs(raw: &str) -> BTreeMap<String, String> {
    let regex = compiled_regex(
        r#"([^\s=/>]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+)))?"#,
        "attribute regex",
    );
    let mut attrs = BTreeMap::new();
    for capture in regex.captures_iter(raw) {
        let name = capture[1].to_ascii_lowercase();
        if name == "/" || name.is_empty() {
            continue;
        }
        let value = capture
            .get(2)
            .or_else(|| capture.get(3))
            .or_else(|| capture.get(4))
            .map(|m| decode_attr(m.as_str()))
            .unwrap_or_default();
        attrs.insert(name, value);
    }
    attrs
}

pub fn parse_html(html: &str) -> Dom {
    let mut dom = Dom {
        nodes: Vec::new(),
        roots: Vec::new(),
        active: None,
    };
    let mut stack: Vec<usize> = Vec::new();
    let mut i = 0usize;
    while i < html.len() {
        let Some(offset) = html[i..].find('<') else {
            break;
        };
        i += offset;
        if html[i..].starts_with("<!--") {
            i = match html[i + 4..].find("-->") {
                Some(end) => i + 4 + end + 3,
                None => html.len(),
            };
            continue;
        }
        if html[i..].starts_with("<!") {
            i = match html[i..].find('>') {
                Some(end) => i + end + 1,
                None => html.len(),
            };
            continue;
        }
        if html[i..].starts_with("</") {
            let end = match html[i..].find('>') {
                Some(end) => i + end + 1,
                None => html.len(),
            };
            let tag = html[i + 2..end.saturating_sub(1)]
                .trim()
                .to_ascii_lowercase();
            if let Some(position) = stack.iter().rposition(|&node| dom.nodes[node].tag == tag) {
                stack.truncate(position);
            }
            i = end;
            continue;
        }
        let start = i;
        let mut j = i + 1;
        let mut quote: Option<char> = None;
        while j < html.len() {
            let ch = html[j..].chars().next().unwrap_or(' ');
            if let Some(active) = quote {
                if ch == active {
                    quote = None;
                }
            } else if ch == '"' || ch == '\'' {
                quote = Some(ch);
            } else if ch == '>' {
                break;
            }
            j += ch.len_utf8();
        }
        if j >= html.len() {
            break;
        }
        let raw = &html[start + 1..j];
        i = j + 1;
        let trimmed = raw.trim_end();
        let self_closing = trimmed.ends_with('/');
        let raw_body = if self_closing {
            trimmed.trim_end_matches('/')
        } else {
            raw
        };
        let name_end = raw_body
            .find(|ch: char| ch.is_whitespace())
            .unwrap_or(raw_body.len());
        let tag = raw_body[..name_end].trim().to_ascii_lowercase();
        if tag.is_empty() {
            continue;
        }
        let attrs = parse_attrs(&raw_body[name_end..]);
        let classes = attrs
            .get("class")
            .map(|value| value.split_whitespace().map(str::to_string).collect())
            .unwrap_or_default();
        let parent = stack.last().copied();
        let id = dom.nodes.len();
        dom.nodes.push(Node {
            tag: tag.clone(),
            attrs,
            classes,
            parent,
            children: Vec::new(),
        });
        match parent {
            Some(parent_id) => dom.nodes[parent_id].children.push(id),
            None => dom.roots.push(id),
        }
        if !self_closing && !is_void(&tag) {
            stack.push(id);
        }
    }
    dom
}

impl Dom {
    pub fn find_id(&self, id: &str) -> Option<usize> {
        self.nodes
            .iter()
            .position(|node| node.attrs.get("id").map(String::as_str) == Some(id))
    }

    pub fn find_class(&self, class: &str) -> Option<usize> {
        self.nodes
            .iter()
            .position(|node| node.classes.iter().any(|item| item == class))
    }

    pub fn attr(&self, node: usize, name: &str) -> Option<String> {
        self.nodes[node].attrs.get(name).cloned()
    }

    pub fn has_attr(&self, node: usize, name: &str) -> bool {
        self.nodes[node].attrs.contains_key(name)
    }

    pub fn set_attr(&mut self, node: usize, name: &str, value: &str) {
        self.nodes[node].attrs.insert(name.to_string(), value.to_string());
        if name == "class" {
            self.nodes[node].classes = value.split_whitespace().map(str::to_string).collect();
        }
    }

    pub fn remove_attr(&mut self, node: usize, name: &str) {
        self.nodes[node].attrs.remove(name);
        if name == "class" {
            self.nodes[node].classes.clear();
        }
    }

    pub fn has_class(&self, node: usize, class: &str) -> bool {
        self.nodes[node].classes.iter().any(|item| item == class)
    }

    pub fn toggle_class(&mut self, node: usize, class: &str, force: Option<bool>) -> bool {
        let on = match force {
            Some(value) => value,
            None => !self.has_class(node, class),
        };
        if on {
            if !self.has_class(node, class) {
                self.nodes[node].classes.push(class.to_string());
            }
        } else {
            self.nodes[node].classes.retain(|item| item != class);
        }
        on
    }

    pub fn contains(&self, ancestor: usize, descendant: usize) -> bool {
        let mut current = Some(descendant);
        while let Some(node) = current {
            if node == ancestor {
                return true;
            }
            current = self.nodes[node].parent;
        }
        false
    }

    pub fn is_inert(&self, node: usize) -> bool {
        let mut current = Some(node);
        while let Some(id) = current {
            if self.has_attr(id, "inert") {
                return true;
            }
            current = self.nodes[id].parent;
        }
        false
    }

    pub fn focus(&mut self, node: usize) {
        if !self.is_inert(node) {
            self.active = Some(node);
        }
    }

    pub fn focusables(&self, root: usize) -> Vec<usize> {
        let mut out = Vec::new();
        fn walk(dom: &Dom, node: usize, out: &mut Vec<usize>) {
            for &child in &dom.nodes[node].children {
                let target = &dom.nodes[child];
                let tag = target.tag.as_str();
                let matched = matches!(tag, "button" | "input" | "select" | "textarea")
                    || (tag == "a" && target.attrs.contains_key("href"))
                    || target.attrs.contains_key("tabindex");
                if matched {
                    out.push(child);
                }
                walk(dom, child, out);
            }
        }
        walk(self, root, &mut out);
        out
    }
}
