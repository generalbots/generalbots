use std::collections::HashMap;

use regex::{Captures, Regex};
use serde_json::{json, Map, Value};

const BLOCKED_TAGS: [&str; 8] = [
    "script", "iframe", "object", "embed", "form", "meta", "link", "base",
];
const URL_ATTRS: [&str; 5] = ["href", "src", "xlink:href", "action", "formaction"];

pub fn escape_text(value: Option<&str>) -> String {
    match value {
        None => String::new(),
        Some(raw) => raw
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&#39;"),
    }
}

pub fn is_script_url(value: &str) -> bool {
    let cleaned: String = value
        .chars()
        .filter(|ch| !matches!(*ch as u32, 0..=0x20 | 0x7f))
        .collect::<String>()
        .to_lowercase();
    cleaned.starts_with("javascript:")
        || cleaned.starts_with("vbscript:")
        || cleaned.starts_with("data:text/html")
}

fn parse_attrs(raw: &str) -> Vec<(String, String)> {
    let re = match Regex::new(
        r#"([^\s=/>]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+)))?"#,
    ) {
        Ok(re) => re,
        Err(_) => return Vec::new(),
    };
    let mut out: Vec<(String, String)> = Vec::new();
    for caps in re.captures_iter(raw) {
        let name = match caps.get(1) {
            Some(value) => value.as_str().to_lowercase(),
            None => continue,
        };
        if name.is_empty() || name == "/" {
            continue;
        }
        let value = if let Some(m) = caps.get(2) {
            m.as_str().to_string()
        } else if let Some(m) = caps.get(3) {
            m.as_str().to_string()
        } else if let Some(m) = caps.get(4) {
            m.as_str().to_string()
        } else {
            String::new()
        };
        out.push((name, value));
    }
    out
}

fn sanitize_tag(tag_text: &str) -> String {
    if tag_text.starts_with("</") {
        return tag_text.to_string();
    }
    if tag_text.starts_with("<!") || tag_text.starts_with("<?") {
        return String::new();
    }
    let open = match Regex::new(r"(?is)^<\s*([a-zA-Z][\w:-]*)(.*?)(/?)>$") {
        Ok(re) => re,
        Err(_) => return tag_text.to_string(),
    };
    let caps = match open.captures(tag_text) {
        Some(caps) => caps,
        None => return tag_text.to_string(),
    };
    let name = caps
        .get(1)
        .map(|m| m.as_str().to_lowercase())
        .unwrap_or_default();
    let raw_attrs = caps.get(2).map(|m| m.as_str()).unwrap_or("");
    let self_closing = caps
        .get(3)
        .map(|m| !m.as_str().is_empty())
        .unwrap_or(false);
    let mut attrs: Vec<(String, String)> = Vec::new();
    for (attr_name, value) in parse_attrs(raw_attrs) {
        if attr_name.starts_with("on") || attr_name == "srcdoc" {
            continue;
        }
        if URL_ATTRS.contains(&attr_name.as_str()) && is_script_url(&value) {
            continue;
        }
        if let Some(existing) = attrs.iter_mut().find(|(key, _)| key.as_str() == attr_name.as_str()) {
            existing.1 = value;
        } else {
            attrs.push((attr_name, value));
        }
    }
    if name == "a" {
        for (key, value) in [("rel", "noopener noreferrer"), ("target", "_blank")] {
            if let Some(existing) = attrs.iter_mut().find(|(attr, _)| attr == key) {
                existing.1 = value.to_string();
            } else {
                attrs.push((key.to_string(), value.to_string()));
            }
        }
    }
    let mut out = format!("<{name}");
    for (key, value) in attrs {
        out.push_str(&format!(" {}=\"{}\"", key, value.replace('"', "&quot;")));
    }
    if self_closing && !matches!(name.as_str(), "img" | "br" | "hr" | "input" | "meta" | "link" | "source") {
        out.push_str(" /");
    }
    out.push('>');
    out
}

pub fn sanitize_html(html: Option<&str>) -> String {
    let input = html.unwrap_or("");
    let mut out = input.replace('\0', "");
    for tag in BLOCKED_TAGS {
        if matches!(tag, "meta" | "link" | "base") {
            let pattern = format!(r"(?is)<{tag}\b[^>]*>");
            if let Ok(re) = Regex::new(&pattern) {
                out = re.replace_all(&out, "").into_owned();
            }
            continue;
        }
        let paired = format!(r"(?is)<{tag}\b[^>]*>.*?</{tag}\s*>");
        if let Ok(re) = Regex::new(&paired) {
            out = re.replace_all(&out, "").into_owned();
        }
        let single = format!(r"(?is)<{tag}\b[^>]*/>");
        if let Ok(re) = Regex::new(&single) {
            out = re.replace_all(&out, "").into_owned();
        }
    }
    let tags = match Regex::new(r"(?is)<[^>]+>") {
        Ok(re) => re,
        Err(_) => return escape_text(Some(input)),
    };
    tags.replace_all(&out, |caps: &Captures<'_>| {
        let text = caps.get(0).map(|m| m.as_str()).unwrap_or("");
        sanitize_tag(text)
    })
    .into_owned()
}

#[derive(Clone, Debug)]
pub struct DocsPayload {
    pub id: String,
    pub content: String,
    pub title: Option<String>,
    pub url: String,
}

impl DocsPayload {
    fn to_json(&self) -> Value {
        let mut map = Map::new();
        map.insert("id".into(), json!(self.id));
        map.insert("content".into(), json!(self.content));
        if let Some(title) = &self.title {
            map.insert("title".into(), json!(title));
        }
        Value::Object(map)
    }
}

#[derive(Default)]
struct DocsEntry {
    next: Option<DocsPayload>,
    running: Option<DocsPayload>,
    title: Option<String>,
    failed: bool,
    source_unchanged: bool,
}

pub struct DocsHarness {
    entries: HashMap<String, DocsEntry>,
    pub saved: HashMap<String, Value>,
    pub requests: Vec<(String, Value)>,
    pub article_html: String,
    pub article_connected: bool,
    pub host_mounted: bool,
    pub host_inert: bool,
    pub host_closing: bool,
    pub docs_close_bound: bool,
    pub status: String,
    pub receipt_cleared: bool,
}

impl DocsHarness {
    pub fn new() -> Self {
        Self {
            entries: HashMap::new(),
            saved: HashMap::new(),
            requests: Vec::new(),
            article_html: String::new(),
            article_connected: true,
            host_mounted: true,
            host_inert: false,
            host_closing: false,
            docs_close_bound: false,
            status: String::new(),
            receipt_cleared: false,
        }
    }
    pub fn bind_docs_close(&mut self) {
        self.docs_close_bound = true;
    }
    pub fn set_article_html(&mut self, html: &str) {
        self.article_html = html.to_string();
    }
    pub fn schedule_save(&mut self, id: &str, content: &str, title: Option<&str>) {
        if id.is_empty() || id == "current" {
            self.status = "Save failed: missing document id".to_string();
            return;
        }
        let entry = self.entries.entry(id.to_string()).or_default();
        if let Some(title) = title {
            entry.title = Some(title.to_string());
        }
        entry.failed = false;
        let url = match &entry.title {
            Some(_) => "/api/docs/save",
            None => "/api/docs/autosave",
        };
        entry.next = Some(DocsPayload {
            id: id.to_string(),
            content: content.to_string(),
            title: entry.title.clone(),
            url: url.to_string(),
        });
        self.status = "Saving...".to_string();
        self.clear_save_receipt();
    }
    fn clear_save_receipt(&mut self) {
        self.receipt_cleared = true;
    }
    pub fn flush_doc_save(&mut self, id: &str) {
        let entry = match self.entries.get_mut(id) {
            Some(entry) => entry,
            None => return,
        };
        if entry.running.is_some() {
            return;
        }
        let payload = match entry.next.take() {
            Some(payload) => payload,
            None => return,
        };
        self.requests
            .push((payload.url.clone(), payload.to_json()));
        if let Some(entry) = self.entries.get_mut(id) {
            entry.running = Some(payload);
        }
    }
    fn complete_running(&mut self, id: &str) {
        let payload = match self.entries.get_mut(id) {
            Some(entry) => match entry.running.take() {
                Some(payload) => payload,
                None => return,
            },
            None => return,
        };
        self.saved.insert(id.to_string(), payload.to_json());
        let cleanup = match self.entries.get(id) {
            Some(entry) => {
                entry.next.is_none() && !entry.failed && !entry.source_unchanged
            }
            None => false,
        };
        if cleanup {
            self.entries.remove(id);
        }
    }
    pub fn flush_and_complete(&mut self, id: &str) {
        loop {
            let has_entry = self.entries.contains_key(id);
            if !has_entry {
                break;
            }
            let has_running = self
                .entries
                .get(id)
                .map(|entry| entry.running.is_some())
                .unwrap_or(false);
            if has_running {
                self.complete_running(id);
                continue;
            }
            let had_next = self
                .entries
                .get(id)
                .map(|entry| entry.next.is_some())
                .unwrap_or(false);
            if !had_next {
                break;
            }
            self.flush_doc_save(id);
            self.complete_running(id);
        }
    }
    pub fn request_close_docs(&mut self) -> bool {
        if self.host_closing {
            return true;
        }
        if !self.host_mounted {
            return true;
        }
        self.host_inert = true;
        self.host_closing = true;
        true
    }
    pub fn finish_close_docs(&mut self) -> bool {
        if !self.host_mounted {
            self.host_closing = false;
            return true;
        }
        self.flush_and_complete("a");
        if self.entries.contains_key("a") {
            self.host_inert = false;
            self.host_closing = false;
            return false;
        }
        self.host_mounted = false;
        self.article_connected = false;
        self.host_inert = false;
        self.host_closing = false;
        true
    }
    pub fn saved_value(&self, id: &str) -> Option<&Value> {
        self.saved.get(id)
    }
}

impl Default for DocsHarness {
    fn default() -> Self {
        Self::new()
    }
}
