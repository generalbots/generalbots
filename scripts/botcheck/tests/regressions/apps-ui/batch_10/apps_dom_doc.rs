//! Document, storage and microtask-flush slice of apps_dom.js.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::apps_ui::batch_10::batch_common::apps_dom::{make_element, Element, Event, Listener};
use crate::apps_ui::batch_10::common;

pub struct TextNode {
    pub node_type: u32,
    pub text_content: String,
}

pub struct Document(Rc<RefCell<DocumentInner>>);

struct DocumentInner {
    ready_state: String,
    body: Element,
    document_element: Element,
    hidden: bool,
    ids: HashMap<String, Element>,
    listeners: HashMap<String, Vec<Listener>>,
}

impl Clone for Document {
    fn clone(&self) -> Self {
        Document(Rc::clone(&self.0))
    }
}

impl Document {
    pub fn new(ready_state: Option<&str>) -> Self {
        let ready = match ready_state {
            Some(value) if !value.is_empty() => value.to_string(),
            _ => "complete".to_string(),
        };
        Document(Rc::new(RefCell::new(DocumentInner {
            ready_state: ready,
            body: make_element("body"),
            document_element: make_element("html"),
            hidden: false,
            ids: HashMap::new(),
            listeners: HashMap::new(),
        })))
    }

    pub fn ready_state(&self) -> String {
        self.0.borrow().ready_state.clone()
    }

    pub fn body(&self) -> Element {
        self.0.borrow().body.clone()
    }

    pub fn document_element(&self) -> Element {
        self.0.borrow().document_element.clone()
    }

    pub fn hidden(&self) -> bool {
        self.0.borrow().hidden
    }

    pub fn set_hidden(&self, value: bool) {
        self.0.borrow_mut().hidden = value;
    }

    pub fn create_element(&self, tag: &str) -> Element {
        make_element(tag)
    }

    pub fn create_text_node(&self, text: &str) -> TextNode {
        TextNode {
            node_type: 3,
            text_content: text.to_string(),
        }
    }

    pub fn get_element_by_id(&self, id: &str) -> Option<Element> {
        self.0.borrow().ids.get(id).cloned()
    }

    pub fn register(&self, id: &str, tag: Option<&str>) -> Element {
        let element = make_element(tag.unwrap_or("div"));
        element.set_attribute("id", id);
        self.0
            .borrow_mut()
            .ids
            .insert(id.to_string(), element.clone());
        element
    }

    pub fn query_selector(&self, selector: &str) -> Option<Element> {
        if let Some(id) = selector.strip_prefix('#') {
            return self.get_element_by_id(id);
        }
        None
    }

    pub fn query_selector_all(&self, selector: &str) -> Vec<Element> {
        let _ = selector;
        Vec::new()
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
}

pub struct MemoryStorage {
    pub data: HashMap<String, String>,
}

pub fn memory_storage(initial: &[(&str, &str)]) -> MemoryStorage {
    MemoryStorage {
        data: initial
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect(),
    }
}

impl MemoryStorage {
    pub fn get_item(&self, key: &str) -> Option<String> {
        self.data.get(key).cloned()
    }

    pub fn set_item(&mut self, key: &str, value: &str) {
        self.data.insert(key.to_string(), value.to_string());
    }

    pub fn remove_item(&mut self, key: &str) {
        self.data.remove(key);
    }
}

pub fn flush(rounds: Option<u32>) -> u32 {
    rounds.unwrap_or(16)
}

pub fn flush_rounds<F: FnMut(u32)>(rounds: Option<u32>, mut step: F) -> u32 {
    let total = flush(rounds);
    for round in 0..total {
        step(round);
    }
    total
}

pub fn read_suite(relative: &str) -> Result<String, String> {
    common::read_suite(relative)
}
