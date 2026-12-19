//! Port of botui/ui/suite/tests/chat-parity-stub-dom.js (shared fixture, no JS assertions).
//! The fixture loads parity IIFEs in a vm; the Rust port captures the stub's
//! DOM/window contract, while JS execution itself is a reported gap.
#![cfg(test)]

use super::common::require;
use serde_json::{json, Value};

#[derive(Clone, Debug)]
pub struct StubNode {
    pub tag_name: String,
    pub class_name: String,
    pub id: String,
    pub hidden: bool,
    pub style: Value,
    pub dataset: Value,
    pub child_nodes: Vec<StubNode>,
    pub children: Vec<StubNode>,
    pub parent_node: Option<Box<StubNode>>,
    pub text: String,
    pub html: String,
    pub computed: Value,
}

impl StubNode {
    pub fn new(tag: &str) -> Self {
        Self {
            tag_name: if tag.is_empty() { "DIV".to_string() } else { tag.to_uppercase() },
            class_name: String::new(),
            id: String::new(),
            hidden: false,
            style: json!({}),
            dataset: json!({}),
            child_nodes: Vec::new(),
            children: Vec::new(),
            parent_node: None,
            text: String::new(),
            html: String::new(),
            computed: json!({ "top": 0, "left": 0, "right": 0, "bottom": 0, "width": 0, "height": 0 }),
        }
    }

    pub fn class_list_add(&mut self, _class: &str) {}
    pub fn class_list_remove(&mut self, _class: &str) {}
    pub fn class_list_contains(&self, _class: &str) -> bool {
        false
    }
    pub fn class_list_toggle(&mut self, _class: &str) {}

    pub fn append_child(&mut self, mut child: StubNode) -> StubNode {
        child.parent_node = Some(Box::new(self.clone()));
        let copy = child.clone();
        self.child_nodes.push(child.clone());
        self.children.push(child);
        copy
    }

    pub fn insert_before(&mut self, mut child: StubNode) -> StubNode {
        child.parent_node = Some(Box::new(self.clone()));
        let copy = child.clone();
        self.child_nodes.push(child.clone());
        self.children.push(child);
        copy
    }

    pub fn remove_child(&mut self) -> Option<StubNode> {
        None
    }

    pub fn remove(&mut self) {}
    pub fn set_attribute(&mut self, _name: &str, _value: &str) {}
    pub fn get_attribute(&self, _name: &str) -> Option<String> {
        None
    }
    pub fn has_attribute(&self, _name: &str) -> bool {
        false
    }
    pub fn remove_attribute(&mut self, _name: &str) {}
    pub fn add_event_listener(&mut self, _kind: &str) {}
    pub fn remove_event_listener(&mut self, _kind: &str) {}
    pub fn query_selector(&self, _selector: &str) -> Option<StubNode> {
        None
    }
    pub fn query_selector_all(&self, _selector: &str) -> Vec<StubNode> {
        Vec::new()
    }
    pub fn closest(&self, _selector: &str) -> Option<StubNode> {
        None
    }
    pub fn contains(&self, _node: &StubNode) -> bool {
        false
    }
    pub fn focus(&mut self) {}
    pub fn blur(&mut self) {}
    pub fn click(&mut self) {}
    pub fn scroll_into_view(&mut self) {}
    pub fn get_bounding_client_rect(&self) -> Value {
        self.computed.clone()
    }
    pub fn set_text_content(&mut self, value: Option<&str>) {
        self.text = value.unwrap_or("").to_string();
    }
    pub fn text_content(&self) -> &str {
        &self.text
    }
    pub fn set_inner_html(&mut self, value: Option<&str>) {
        self.html = value.unwrap_or("").to_string();
    }
    pub fn inner_html(&self) -> &str {
        &self.html
    }
}

#[derive(Clone, Debug)]
pub struct StubDocument {
    pub ready_state: String,
    pub document_element: StubNode,
    pub body: StubNode,
    pub head: StubNode,
    pub events: Vec<String>,
}

impl StubDocument {
    pub fn new() -> Self {
        Self {
            ready_state: "loading".to_string(),
            document_element: StubNode::new("html"),
            body: StubNode::new("body"),
            head: StubNode::new("head"),
            events: Vec::new(),
        }
    }

    pub fn create_element(&self, tag: &str) -> StubNode {
        StubNode::new(tag)
    }

    pub fn create_text_node(&self, text: &str) -> Value {
        json!({ "textContent": text })
    }

    pub fn get_element_by_id(&self, _id: &str) -> Option<StubNode> {
        None
    }
    pub fn query_selector(&self, _selector: &str) -> Option<StubNode> {
        None
    }
    pub fn query_selector_all(&self, _selector: &str) -> Vec<StubNode> {
        Vec::new()
    }
    pub fn add_event_listener(&mut self, kind: &str) {
        self.events.push(kind.to_string());
    }
    pub fn remove_event_listener(&mut self, _kind: &str) {}
    pub fn dispatch_event(&self) -> bool {
        true
    }
    pub fn create_event(&self) -> Value {
        json!({ "initEvent": true })
    }
}

#[derive(Clone, Debug)]
pub struct StubWindow {
    pub document: StubDocument,
    pub location_href: String,
    pub location_hash: String,
    pub location_pathname: String,
    pub location_search: String,
    pub navigator_language: String,
    pub navigator_user_agent: String,
    pub match_media_matches: bool,
    pub storage: std::collections::BTreeMap<String, String>,
    pub console_messages: Vec<String>,
    pub computed_style: std::collections::BTreeMap<String, String>,
    pub mutation_observer_observed: bool,
}

impl StubWindow {
    pub fn new() -> Self {
        Self {
            document: StubDocument::new(),
            location_href: "http://localhost:3000/chat".to_string(),
            location_hash: String::new(),
            location_pathname: "/chat".to_string(),
            location_search: String::new(),
            navigator_language: "en".to_string(),
            navigator_user_agent: "stub".to_string(),
            match_media_matches: false,
            storage: std::collections::BTreeMap::new(),
            console_messages: Vec::new(),
            computed_style: std::collections::BTreeMap::new(),
            mutation_observer_observed: false,
        }
    }

    pub fn local_storage_get(&self, key: &str) -> Option<&String> {
        self.storage.get(key)
    }

    pub fn local_storage_set(&mut self, key: &str, value: &str) {
        self.storage.insert(key.to_string(), value.to_string());
    }

    pub fn local_storage_remove(&mut self, key: &str) {
        self.storage.remove(key);
    }

    pub fn match_media(&self) -> Value {
        json!({ "matches": self.match_media_matches, "addEventListener": true, "addListener": true })
    }

    pub fn request_animation_frame(&self) -> &'static str {
        "cb"
    }

    pub fn set_timeout(&self, _ms: u64) -> u64 {
        0
    }
    pub fn set_interval(&self, _ms: u64) -> u64 {
        0
    }
    pub fn clear_timeout(&self, _id: u64) {}
    pub fn clear_interval(&self, _id: u64) {}

    pub fn fetch(&self) -> Value {
        json!({ "ok": false, "status": 0, "body": {} })
    }

    pub fn get_computed_style(&self, property: &str) -> String {
        self.computed_style.get(property).cloned().unwrap_or_default()
    }

    pub fn observe_mutation(&mut self) {
        self.mutation_observer_observed = true;
    }

    pub fn create_custom_event(name: &str, detail: Value) -> Value {
        json!({ "type": name, "detail": detail })
    }

    pub fn console_error(&mut self, message: &str) {
        self.console_messages.push(format!("error:{message}"));
    }
    pub fn console_warn(&mut self, message: &str) {
        self.console_messages.push(format!("warn:{message}"));
    }
    pub fn console_log(&mut self, message: &str) {
        self.console_messages.push(format!("log:{message}"));
    }
}

#[test]
fn stub_node_defaults_and_noop_queries_match_fixture() -> Result<(), String> {
    let node = StubNode::new("div");
    require(node.tag_name == "DIV", "tag uppercased")?;
    require(node.class_name.is_empty() && node.id.is_empty() && !node.hidden, "defaults")?;
    require(
        node.style == json!({}) && node.dataset == json!({}) && node.children.is_empty(),
        "style/dataset/children defaults",
    )?;
    require(node.text.is_empty() && node.html.is_empty() && node.parent_node.is_none(), "text/html/parent defaults")?;
    require(node.query_selector(".x").is_none(), "querySelector null")?;
    require(node.query_selector_all(".x").is_empty(), "querySelectorAll []")?;
    require(node.get_attribute("x").is_none(), "getAttribute null")?;
    require(!node.has_attribute("x"), "hasAttribute false")?;
    require(node.closest("div").is_none(), "closest null")?;
    require(!node.contains(&StubNode::new("span")), "contains false")?;
    require(
        node.get_bounding_client_rect() == json!({ "top": 0, "left": 0, "right": 0, "bottom": 0, "width": 0, "height": 0 }),
        "zero rect",
    )?;
    Ok(())
}

#[test]
fn stub_node_children_text_and_class_contract() -> Result<(), String> {
    let mut parent = StubNode::new("div");
    let child = StubNode::new("span");
    let appended = parent.append_child(child);
    require(parent.child_nodes.len() == 1 && parent.children.len() == 1, "appendChild stores child")?;
    require(appended.parent_node.is_some(), "returned child has parent pointer in fixture")?;
    require(parent.insert_before(StubNode::new("b")).tag_name == "B", "insertBefore returns child")?;
    require(parent.remove_child().is_none(), "removeChild returns null")?;
    parent.set_text_content(Some("text"));
    require(parent.text_content() == "text", "textContent stored")?;
    parent.set_text_content(None);
    require(parent.text_content().is_empty(), "null textContent becomes empty")?;
    parent.set_inner_html(Some("<b>x</b>"));
    require(parent.inner_html() == "<b>x</b>", "innerHTML stored")?;
    require(!parent.class_list_contains("x"), "classList.contains false")?;
    parent.class_list_add("x");
    parent.class_list_remove("x");
    parent.class_list_toggle("x");
    parent.set_attribute("data-x", "1");
    parent.remove_attribute("data-x");
    parent.add_event_listener("click");
    parent.remove_event_listener("click");
    parent.focus();
    parent.blur();
    parent.click();
    parent.scroll_into_view();
    parent.remove();
    let mut doc = StubDocument::new();
    require(doc.create_event()["initEvent"] == true, "createEvent initEvent")?;
    doc.remove_event_listener("x");
    Ok(())
}

#[test]
fn stub_document_and_window_contract_matches_fixture() -> Result<(), String> {
    let mut win = StubWindow::new();
    require(win.document.ready_state == "loading", "modules queue DOMContentLoaded")?;
    require(win.document.document_element.tag_name == "HTML", "documentElement")?;
    require(win.document.body.tag_name == "BODY" && win.document.head.tag_name == "HEAD", "body/head")?;
    require(
        win.document.get_element_by_id("anything").is_none(),
        "getElementById always null",
    )?;
    require(win.document.create_text_node("t")["textContent"] == "t", "text node")?;
    win.document.add_event_listener("DOMContentLoaded");
    require(win.document.events == vec!["DOMContentLoaded"], "document listener recorded")?;
    require(win.document.dispatch_event(), "document dispatch returns true")?;
    require(win.location_href == "http://localhost:3000/chat", "location href")?;
    require(win.location_pathname == "/chat", "location pathname")?;
    require(win.navigator_language == "en" && win.navigator_user_agent == "stub", "navigator")?;
    require(win.match_media()["matches"] == false, "matchMedia does not match")?;
    require(win.request_animation_frame() == "cb", "rAF returns callback")?;
    require(win.set_timeout(1) == 0 && win.set_interval(1) == 0, "timers return 0")?;
    require(win.fetch()["ok"] == false && win.fetch()["status"] == 0, "fetch stub fails")?;
    require(win.get_computed_style("color").is_empty(), "computed style empty")?;
    win.observe_mutation();
    require(win.mutation_observer_observed, "mutation observer toggles")?;
    require(
        StubWindow::create_custom_event("x", json!({ "a": 1 }))["detail"]["a"] == 1,
        "CustomEvent detail",
    )?;
    win.console_error("e");
    win.console_warn("w");
    win.console_log("l");
    require(
        win.console_messages == vec!["error:e", "warn:w", "log:l"],
        "console methods captured",
    )?;
    win.local_storage_set("k", "v");
    require(win.local_storage_get("k").map(String::as_str) == Some("v"), "localStorage set/get")?;
    win.local_storage_remove("k");
    require(win.local_storage_get("k").is_none(), "localStorage remove")?;
    Ok(())
}
