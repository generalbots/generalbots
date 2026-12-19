//! Pure Rust helpers for the docs-nav slice (#2485).

use serde_json::Value;
use std::collections::BTreeMap;

pub fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub fn pad8(number: u64) -> String {
    let mut text = number.to_string();
    while text.len() < 8 {
        text.insert(0, '0');
    }
    text
}

pub fn deterministic_uuid(counter: u64) -> String {
    format!("{}-0000-4000-8000-000000000000", pad8(counter))
}

pub fn doc_key(doc_id: Option<&str>, name: &str) -> String {
    let id = match doc_id {
        Some(value) if !value.is_empty() => value,
        _ => "current",
    };
    format!("docs2485:{id}:{name}")
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrCall {
    pub key: String,
    pub fallback: String,
    pub params: Option<Value>,
}

#[derive(Default)]
pub struct TrRecorder {
    pub calls: Vec<TrCall>,
}

impl TrRecorder {
    pub fn tr(&mut self, key: &str, fallback: &str, params: Option<Value>) -> String {
        self.calls.push(TrCall {
            key: key.to_string(),
            fallback: fallback.to_string(),
            params,
        });
        fallback.to_string()
    }
}

#[derive(Default)]
pub struct NavStore {
    pub store: BTreeMap<String, String>,
    pub doc_id: Option<String>,
}

impl NavStore {
    pub fn doc_key(&self, name: &str) -> String {
        doc_key(self.doc_id.as_deref(), name)
    }

    pub fn write_store(&mut self, name: &str, value: &Value) -> bool {
        let key = self.doc_key(name);
        self.store.insert(key, value.to_string());
        true
    }

    pub fn read_store(&self, name: &str) -> Option<Value> {
        let key = self.doc_key(name);
        let raw = self.store.get(&key)?;
        let parsed: Result<Value, _> = serde_json::from_str(raw);
        match parsed {
            Ok(value) if !value.is_null() => Some(value),
            _ => None,
        }
    }
}

pub fn validate_html(html: &str, original: &str) -> bool {
    let source = html;
    let blocked = r"(?i)<\s*(script|iframe|object|embed|link|meta|style|form)\b";
    if crate::apps_ui::batch_96::folder_root::support::regex_is_match(source, blocked) {
        return false;
    }
    if crate::apps_ui::batch_96::folder_root::support::regex_is_match(source, r"(?i)\son[a-z]+\s*=") {
        return false;
    }
    if crate::apps_ui::batch_96::folder_root::support::regex_is_match(source, r"(?i)javascript\s*:") {
        return false;
    }
    if !original.trim().is_empty() && source.trim().is_empty() {
        return false;
    }
    true
}

pub fn search_scopes(article: Option<&[ScopeNode]>, article_text: &str) -> Vec<(String, String)> {
    let nodes = match article {
        Some(value) => value,
        None => return Vec::new(),
    };
    let order = ["body", "headers", "footers", "footnotes", "comments", "textboxes", "embedded"];
    let mut out = Vec::new();
    for scope in order {
        for node in nodes {
            if !scope_matches(scope, node) {
                continue;
            }
            let mut text = node.text.clone();
            if text.trim().is_empty() {
                if let Some(alt) = node.attrs.get("alt") {
                    text = alt.clone();
                } else if let Some(label) = node.attrs.get("aria-label") {
                    text = label.clone();
                }
            }
            if !text.trim().is_empty() {
                out.push((scope.to_string(), text));
            }
        }
    }
    if out.is_empty() {
        out.push(("body".to_string(), article_text.to_string()));
    }
    out
}

#[derive(Clone, Debug)]
pub struct ScopeNode {
    pub tag: String,
    pub attrs: BTreeMap<String, String>,
    pub text: String,
}

fn scope_matches(scope: &str, node: &ScopeNode) -> bool {
    let tag = node.tag.to_lowercase();
    let class = match node.attrs.get("class") {
        Some(value) => value.as_str(),
        None => "",
    };
    let classes: Vec<&str> = class.split_whitespace().collect();
    match scope {
        "body" => matches!(
            tag.as_str(),
            "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "li" | "blockquote" | "pre" | "td" | "th" | "figcaption"
        ),
        "headers" => node.attrs.contains_key("data-gb-header") || tag == "header" || classes.contains(&"docs-header-zone"),
        "footers" => node.attrs.contains_key("data-gb-footer") || tag == "footer" || classes.contains(&"docs-footer-zone"),
        "footnotes" => {
            node.attrs.contains_key("data-gb-footnote")
                || classes.contains(&"footnote")
                || classes.contains(&"dc-footnote")
                || node.attrs.contains_key("data-footnote")
        }
        "comments" => {
            node.attrs.contains_key("data-gb-comment")
                || classes.contains(&"gb-comment")
                || classes.contains(&"dc-comment")
                || node.attrs.contains_key("data-comment-id")
        }
        "textboxes" => {
            node.attrs.contains_key("data-gb-textbox") || classes.contains(&"gb-textbox") || tag == "figure"
        }
        "embedded" => {
            (tag == "img" && node.attrs.contains_key("alt"))
                || (tag == "svg" && node.attrs.contains_key("aria-label"))
                || node.attrs.contains_key("data-gb-embedded")
        }
        _ => false,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct OutlineNode {
    pub tag: String,
    pub id: Option<String>,
    pub text: String,
}

pub fn heading_level(tag: &str) -> Option<usize> {
    let lower = tag.to_lowercase();
    if lower.len() == 2 && lower.starts_with('h') {
        let digit = lower.as_bytes()[1];
        if (b'1'..=b'6').contains(&digit) {
            return Some((digit - b'0') as usize);
        }
    }
    None
}

pub fn heading_indices(nodes: &[OutlineNode]) -> Vec<usize> {
    nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| heading_level(&node.tag).is_some())
        .map(|(index, _)| index)
        .collect()
}

pub fn collect_section(nodes: &[OutlineNode], heading_index: usize) -> Vec<OutlineNode> {
    let level = match nodes.get(heading_index).and_then(|node| heading_level(&node.tag)) {
        Some(value) => value,
        None => return Vec::new(),
    };
    let mut out = Vec::new();
    out.push(nodes[heading_index].clone());
    for node in nodes.iter().skip(heading_index + 1) {
        if let Some(next_level) = heading_level(&node.tag) {
            if next_level <= level {
                break;
            }
        }
        out.push(node.clone());
    }
    out
}

pub fn reorder_heading_sections(nodes: &mut Vec<OutlineNode>, from: usize, to: usize) -> bool {
    let heads = heading_indices(nodes);
    if from >= heads.len() || to >= heads.len() || from == to {
        return false;
    }
    let source_start = heads[from];
    let source_level = match heading_level(&nodes[source_start].tag) {
        Some(value) => value,
        None => return false,
    };
    let mut source_end = nodes.len();
    for index in (source_start + 1)..nodes.len() {
        if let Some(level) = heading_level(&nodes[index].tag) {
            if level <= source_level {
                source_end = index;
                break;
            }
        }
    }
    let target_start = heads[to];
    let moved: Vec<OutlineNode> = nodes[source_start..source_end].to_vec();
    let moved_len = moved.len();
    nodes.drain(source_start..source_end);
    if from < to {
        let target_index = target_start.saturating_sub(moved_len);
        let mut target_end = nodes.len();
        if target_index < nodes.len() {
            let target_level = match heading_level(&nodes[target_index].tag) {
                Some(value) => value,
                None => 6,
            };
            for index in (target_index + 1)..nodes.len() {
                if let Some(level) = heading_level(&nodes[index].tag) {
                    if level <= target_level {
                        target_end = index;
                        break;
                    }
                }
            }
        }
        let insert_at = target_end.min(nodes.len());
        for (offset, node) in moved.into_iter().enumerate() {
            nodes.insert(insert_at + offset, node);
        }
        true
    } else {
        let insert_at = target_start.min(nodes.len());
        for (offset, node) in moved.into_iter().enumerate() {
            nodes.insert(insert_at + offset, node);
        }
        true
    }
}

pub fn get_article<'a>(active: Option<&'a str>, query: Option<&'a str>) -> Option<&'a str> {
    active.or(query)
}

pub struct ScrollHost {
    pub scroll_top: i64,
    pub scroll_to_present: bool,
    pub last_scroll_to: Option<(i64, String)>,
}

pub fn jump_to_offset(host: &mut ScrollHost, offset: i64) -> bool {
    let top = (host.scroll_top + offset).max(0);
    if host.scroll_to_present {
        host.last_scroll_to = Some((top, "smooth".to_string()));
    } else {
        host.scroll_top = top;
    }
    true
}

pub struct BootModel {
    pub ready_state: String,
    pub nav_clicks: usize,
    pub bm_clicks: usize,
    pub qp_clicks: usize,
    pub refresh_called: usize,
    pub booted: bool,
}

impl BootModel {
    pub fn new(ready_state: &str) -> Self {
        BootModel {
            ready_state: ready_state.to_string(),
            nav_clicks: 0,
            bm_clicks: 0,
            qp_clicks: 0,
            refresh_called: 0,
            booted: false,
        }
    }

    pub fn dom_content_loaded(&mut self) {
        if self.booted {
            return;
        }
        self.booted = true;
        self.refresh_called += 1;
        self.nav_clicks += 1;
        self.bm_clicks += 1;
        self.qp_clicks += 1;
    }

    pub fn dispatch_after_swap(&mut self, target_id: &str) {
        if target_id == "docs-content" || target_id == "docs-panel-body" {
            self.refresh_called += 1;
        }
    }

    pub fn deep_link(&mut self) {
        self.refresh_called += 1;
    }
}

pub fn undo_shortcut(
    ctrl: bool,
    key: &str,
    shift: bool,
    dialog_present: bool,
    undo_replace: &mut dyn FnMut() -> bool,
) -> bool {
    if ctrl && key.to_lowercase() == "z" && !shift && dialog_present {
        if undo_replace() {
            return true;
        }
    }
    false
}
