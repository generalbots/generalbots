//! Port of botui/tests/lib/apps_dom.js — deterministic DOM/storage sandbox.

use regex::Regex;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;



pub type Listener = Rc<RefCell<Box<dyn FnMut(&Event)>>>;

#[derive(Clone)]
pub struct Event {
    pub event_type: String,
    pub target: Option<Element>,
    pub current_target: Option<Element>,
    prevented: Cell<bool>,
    stopped: Cell<bool>,
}

impl Event {
    pub fn new(event_type: &str, target: Option<Element>, current_target: Option<Element>) -> Self {
        Self {
            event_type: event_type.to_string(),
            target,
            current_target,
            prevented: Cell::new(false),
            stopped: Cell::new(false),
        }
    }

    pub fn prevent_default(&self) {
        self.prevented.set(true);
    }

    pub fn stop_propagation(&self) {
        self.stopped.set(true);
    }

    pub fn default_prevented(&self) -> bool {
        self.prevented.get()
    }

    pub fn propagation_stopped(&self) -> bool {
        self.stopped.get()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub top: i32,
    pub left: i32,
    pub right: i32,
    pub bottom: i32,
    pub width: i32,
    pub height: i32,
}

pub struct Node {
    pub tag_name: String,
    pub id: String,
    pub attributes: BTreeMap<String, String>,
    pub children: Vec<Element>,
    pub parent: Option<Element>,
    pub listeners: HashMap<String, Vec<Listener>>,
    pub text_content: String,
    pub value: String,
    pub hidden: bool,
    pub disabled: bool,
    pub focused: bool,
    pub checked: bool,
    pub style: BTreeMap<String, String>,
    pub dataset: BTreeMap<String, String>,
    class_name: String,
    html: String,
}

#[derive(Clone)]
pub struct Element(Rc<RefCell<Node>>);

pub fn make_element(tag: &str) -> Element {
    let tag_name = if tag.is_empty() { "div" } else { tag }.to_uppercase();
    Element(Rc::new(RefCell::new(Node {
        tag_name,
        id: String::new(),
        attributes: BTreeMap::new(),
        children: Vec::new(),
        parent: None,
        listeners: HashMap::new(),
        text_content: String::new(),
        value: String::new(),
        hidden: false,
        disabled: false,
        focused: false,
        checked: false,
        style: BTreeMap::new(),
        dataset: BTreeMap::new(),
        class_name: String::new(),
        html: String::new(),
    })))
}

impl Element {
    pub fn tag_name(&self) -> String {
        self.0.borrow().tag_name.clone()
    }

    pub fn id(&self) -> String {
        self.0.borrow().id.clone()
    }

    pub fn class_name(&self) -> String {
        self.0.borrow().class_name.clone()
    }

    pub fn set_class_name(&self, value: &str) {
        self.0.borrow_mut().class_name = value.to_string();
    }

    pub fn class_add(&self, name: &str) {
        let mut node = self.0.borrow_mut();
        if !format!(" {} ", node.class_name).contains(&format!(" {name} ")) {
            node.class_name = format!("{} {}", node.class_name, name).trim().to_string();
        }
    }

    pub fn class_remove(&self, name: &str) {
        let mut node = self.0.borrow_mut();
        node.class_name = format!(" {} ", node.class_name)
            .replace(&format!(" {name} "), " ")
            .trim()
            .to_string();
    }

    pub fn class_contains(&self, name: &str) -> bool {
        let node = self.0.borrow();
        format!(" {} ", node.class_name).contains(&format!(" {name} "))
    }

    pub fn class_toggle(&self, name: &str, force: Option<bool>) -> bool {
        let on = force.unwrap_or_else(|| !self.class_contains(name));
        if on {
            self.class_add(name);
        } else {
            self.class_remove(name);
        }
        on
    }

    pub fn set_attribute(&self, name: &str, value: &str) {
        let mut node = self.0.borrow_mut();
        node.attributes.insert(name.to_string(), value.to_string());
        if name == "id" {
            node.id = value.to_string();
        }
    }

    pub fn get_attribute(&self, name: &str) -> Option<String> {
        self.0.borrow().attributes.get(name).cloned()
    }

    pub fn remove_attribute(&self, name: &str) {
        self.0.borrow_mut().attributes.remove(name);
    }

    pub fn inner_html(&self) -> String {
        self.0.borrow().html.clone()
    }

    pub fn set_inner_html(&self, value: &str) {
        let mut node = self.0.borrow_mut();
        node.html = value.to_string();
        if value.is_empty() {
            node.children.clear();
        }
    }

    pub fn text_content(&self) -> String {
        self.0.borrow().text_content.clone()
    }

    pub fn set_text_content(&self, value: &str) {
        self.0.borrow_mut().text_content = value.to_string();
    }

    pub fn value(&self) -> String {
        self.0.borrow().value.clone()
    }

    pub fn set_value(&self, value: &str) {
        self.0.borrow_mut().value = value.to_string();
    }

    pub fn set_hidden(&self, value: bool) {
        self.0.borrow_mut().hidden = value;
    }

    pub fn is_hidden(&self) -> bool {
        self.0.borrow().hidden
    }

    pub fn set_disabled(&self, value: bool) {
        self.0.borrow_mut().disabled = value;
    }

    pub fn is_disabled(&self) -> bool {
        self.0.borrow().disabled
    }

    pub fn is_focused(&self) -> bool {
        self.0.borrow().focused
    }

    pub fn set_checked(&self, value: bool) {
        self.0.borrow_mut().checked = value;
    }

    pub fn is_checked(&self) -> bool {
        self.0.borrow().checked
    }

    pub fn set_style(&self, name: &str, value: &str) {
        self.0.borrow_mut().style.insert(name.to_string(), value.to_string());
    }

    pub fn style_value(&self, name: &str) -> Option<String> {
        self.0.borrow().style.get(name).cloned()
    }

    pub fn set_dataset(&self, name: &str, value: &str) {
        self.0.borrow_mut().dataset.insert(name.to_string(), value.to_string());
    }

    pub fn dataset_value(&self, name: &str) -> Option<String> {
        self.0.borrow().dataset.get(name).cloned()
    }

    pub fn children(&self) -> Vec<Element> {
        self.0.borrow().children.clone()
    }

    pub fn append_child(&self, child: &Element) -> Element {
        child.0.borrow_mut().parent = Some(self.clone());
        self.0.borrow_mut().children.push(child.clone());
        child.clone()
    }

    pub fn remove_child(&self, child: &Element) -> Element {
        self.0.borrow_mut().children.retain(|node| !same_node(node, child));
        child.clone()
    }

    pub fn add_event_listener(&self, event_type: &str, handler: Listener) {
        self.0
            .borrow_mut()
            .listeners
            .entry(event_type.to_string())
            .or_default()
            .push(handler);
    }

    pub fn remove_event_listener(&self, event_type: &str, handler: &Listener) {
        if let Some(list) = self.0.borrow_mut().listeners.get_mut(event_type) {
            list.retain(|entry| !Rc::ptr_eq(entry, handler));
        }
    }

    pub fn dispatch_event(&self, event: &Event) -> bool {
        let handlers = self
            .0
            .borrow()
            .listeners
            .get(&event.event_type)
            .cloned()
            .unwrap_or_default();
        for handler in handlers {
            let mut callback = handler.borrow_mut();
            callback(event);
        }
        true
    }

    pub fn click(&self) -> bool {
        let event = Event::new("click", Some(self.clone()), Some(self.clone()));
        self.dispatch_event(&event)
    }

    pub fn focus(&self) {
        self.0.borrow_mut().focused = true;
    }

    pub fn closest(&self) -> Option<Element> {
        None
    }

    pub fn query_selector(&self, selector: &str) -> Option<Element> {
        self.query_selector_all(selector).into_iter().next()
    }

    pub fn query_selector_all(&self, selector: &str) -> Vec<Element> {
        let mut out = Vec::new();
        visit_descendants(self, selector, &mut out);
        out
    }

    pub fn set_pointer_capture(&self) {}

    pub fn bounding_rect(&self) -> Rect {
        Rect {
            top: 0,
            left: 0,
            right: 100,
            bottom: 40,
            width: 100,
            height: 40,
        }
    }
}

fn visit_descendants(element: &Element, selector: &str, out: &mut Vec<Element>) {
    let children = element.children();
    for child in children {
        if matches_selector(&child, selector) {
            out.push(child.clone());
        }
        visit_descendants(&child, selector, out);
    }
}

pub fn same_node(left: &Element, right: &Element) -> bool {
    Rc::ptr_eq(&left.0, &right.0)
}

pub fn matches_selector(element: &Element, selector: &str) -> bool {
    let value = selector.trim();
    if value.is_empty() {
        return false;
    }
    if let Some(id) = value.strip_prefix('#') {
        return element.id() == id;
    }
    if let Some(class) = value.strip_prefix('.') {
        return element.class_contains(class);
    }
    if value.starts_with('[') {
        let pattern = Regex::new(r#"^\[([\w-]+)(?:="([^"]*)")?\]$"#).ok();
        let Some(regex) = pattern else { return false; };
        let Some(captures) = regex.captures(value) else { return false; };
        let name = captures.get(1).map(|m| m.as_str()).unwrap_or("");
        let expected = captures.get(2).map(|m| m.as_str());
        let actual = element.get_attribute(name);
        return match (expected, actual) {
            (Some(want), Some(have)) => want == have,
            (None, Some(_)) => true,
            _ => false,
        };
    }
    element.tag_name() == value.to_uppercase()
}

pub use crate::apps_ui::batch_10::batch_common::apps_dom_doc::{
    flush, flush_rounds, memory_storage, read_suite, Document, MemoryStorage, TextNode,
};
