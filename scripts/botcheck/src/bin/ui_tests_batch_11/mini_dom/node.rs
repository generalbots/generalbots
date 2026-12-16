use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::{Rc, Weak};

use super::parse::{parse_into, serialize};
use super::selector;

pub type NodeRef = Rc<RefCell<Node>>;
pub type Listener = Rc<dyn Fn(&Event, &NodeRef)>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Style {
    props: BTreeMap<String, String>,
}

impl Style {
    pub fn set_property(&mut self, name: &str, value: &str) {
        self.props.insert(name.to_string(), value.to_string());
    }
    pub fn remove_property(&mut self, name: &str) {
        self.props.remove(name);
    }
    pub fn get_property_value(&self, name: &str) -> String {
        self.props.get(name).cloned().unwrap_or_default()
    }
    pub fn get(&self, name: &str) -> Option<&str> {
        self.props.get(name).map(String::as_str)
    }
    pub fn set(&mut self, name: &str, value: &str) {
        self.set_property(name, value);
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Rect {
    pub top: f64,
    pub bottom: f64,
    pub left: f64,
    pub right: f64,
    pub width: f64,
    pub height: f64,
}

pub struct Event {
    pub event_type: String,
    pub target: NodeRef,
    pub default_prevented: Cell<bool>,
    pub stopped: Cell<bool>,
}

impl Event {
    pub fn new(event_type: &str, target: NodeRef) -> Self {
        Self {
            event_type: event_type.to_string(),
            target,
            default_prevented: Cell::new(false),
            stopped: Cell::new(false),
        }
    }
    pub fn prevent_default(&self) {
        self.default_prevented.set(true);
    }
    pub fn stop_propagation(&self) {
        self.stopped.set(true);
    }
    pub fn type_name(&self) -> &str {
        &self.event_type
    }
}

pub struct Node {
    pub node_type: u8,
    pub tag_name: String,
    pub node_value: String,
    pub children: Vec<NodeRef>,
    pub parent: Option<Weak<RefCell<Node>>>,
    pub attributes: Vec<(String, String)>,
    pub class_name: String,
    pub _text: Option<String>,
    pub _inner_html: Option<String>,
    pub listeners: HashMap<String, Vec<Listener>>,
    pub style: Style,
    pub value: String,
    pub checked: bool,
    pub disabled: bool,
    pub hidden: bool,
    pub required: bool,
    pub tab_index: i32,
    pub input_type: String,
    pub rect: Rect,
    pub scroll_top: f64,
    pub scroll_left: f64,
    pub scroll_height: f64,
    pub client_height: f64,
    pub client_width: f64,
    pub owner: Option<Weak<RefCell<Node>>>,
    pub active_element: Rc<RefCell<Option<NodeRef>>>,
}

impl Node {
    fn base(node_type: u8, tag: &str, owner: Option<&NodeRef>) -> Self {
        let active = match owner {
            Some(doc) => match doc.try_borrow() {
                Ok(data) => Rc::clone(&data.active_element),
                Err(_) => Rc::new(RefCell::new(None)),
            },
            None => Rc::new(RefCell::new(None)),
        };
        Self {
            node_type,
            tag_name: tag.to_uppercase(),
            node_value: String::new(),
            children: Vec::new(),
            parent: None,
            attributes: Vec::new(),
            class_name: String::new(),
            _text: None,
            _inner_html: None,
            listeners: HashMap::new(),
            style: Style::default(),
            value: String::new(),
            checked: false,
            disabled: false,
            hidden: false,
            required: false,
            tab_index: -1,
            input_type: String::new(),
            rect: Rect::default(),
            scroll_top: 0.0,
            scroll_left: 0.0,
            scroll_height: 0.0,
            client_height: 0.0,
            client_width: 0.0,
            owner: owner.map(Rc::downgrade),
            active_element: active,
        }
    }

    pub fn new_element(owner: Option<&NodeRef>, tag: &str) -> Self {
        Self::base(1, tag, owner)
    }
    pub fn new_text(owner: Option<&NodeRef>, value: &str) -> Self {
        let mut node = Self::base(3, "#text", owner);
        node.node_value = value.to_string();
        node
    }
    pub fn new_fragment(owner: Option<&NodeRef>) -> Self {
        Self::base(11, "#fragment", owner)
    }
    pub fn new_document() -> Self {
        let mut node = Self::base(9, "#document", None);
        node.active_element = Rc::new(RefCell::new(None));
        node
    }

    pub fn get_attribute(&self, name: &str) -> Option<String> {
        let key = name.to_lowercase();
        self.attributes
            .iter()
            .find(|(attr, _)| attr.as_str() == key.as_str())
            .map(|(_, value)| value.clone())
    }

    pub fn has_attribute(&self, name: &str) -> bool {
        let key = name.to_lowercase();
        self.attributes.iter().any(|(attr, _)| attr.as_str() == key.as_str())
    }

    pub fn set_attribute(&mut self, name: &str, value: &str) {
        let key = name.to_lowercase();
        let val = value.to_string();
        if let Some(entry) = self.attributes.iter_mut().find(|(attr, _)| attr.as_str() == key.as_str()) {
            entry.1 = val.clone();
        } else {
            self.attributes.push((key.clone(), val.clone()));
        }
        match key.as_str() {
            "class" => self.class_name = val,
            "required" => self.required = true,
            "disabled" => self.disabled = true,
            "hidden" => self.hidden = true,
            "checked" => self.checked = true,
            "tabindex" => self.tab_index = val.parse().unwrap_or(0),
            "type" => self.input_type = val,
            "value" => self.value = val,
            _ => {}
        }
    }

    pub fn remove_attribute(&mut self, name: &str) {
        let key = name.to_lowercase();
        self.attributes.retain(|(attr, _)| *attr != key);
        match key.as_str() {
            "class" => self.class_name.clear(),
            "required" => self.required = false,
            "disabled" => self.disabled = false,
            "hidden" => self.hidden = false,
            "checked" => self.checked = false,
            _ => {}
        }
    }

    pub fn class_list(&self) -> Vec<String> {
        self.class_name
            .split_whitespace()
            .filter(|name| !name.is_empty())
            .map(str::to_string)
            .collect()
    }
}

pub fn new_element(doc: &NodeRef, tag: &str) -> NodeRef {
    Rc::new(RefCell::new(Node::new_element(Some(doc), tag)))
}
pub fn new_orphan_element(tag: &str) -> NodeRef {
    Rc::new(RefCell::new(Node::new_element(None, tag)))
}
pub fn new_text(doc: &NodeRef, value: &str) -> NodeRef {
    Rc::new(RefCell::new(Node::new_text(Some(doc), value)))
}
pub fn new_orphan_text(value: &str) -> NodeRef {
    Rc::new(RefCell::new(Node::new_text(None, value)))
}


include!("tree.rs");
include!("events.rs");
include!("extras.rs");
