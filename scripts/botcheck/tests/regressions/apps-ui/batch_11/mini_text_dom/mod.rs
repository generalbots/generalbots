use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use regex::Regex;

pub type TextRef = Rc<RefCell<TextData>>;
pub type ElementRef = Rc<RefCell<ElementData>>;
pub type FragmentRef = Rc<RefCell<FragmentData>>;
pub type Listener = Rc<dyn Fn(&TextEvent)>;

#[derive(Clone)]
pub enum TNode {
    Text(TextRef),
    Element(ElementRef),
    Fragment(FragmentRef),
}

pub struct TextEvent {
    pub event_type: String,
    pub target: TNode,
    pub current_target: RefCell<Option<TNode>>,
    pub stopped: Cell<bool>,
}

impl TextEvent {
    pub fn stop_propagation(&self) {
        self.stopped.set(true);
    }
}

#[derive(Clone)]
pub struct Document {
    pub data: Rc<RefCell<DocumentData>>,
}

pub struct DocumentData {
    pub document_element: Option<TNode>,
    pub body: Option<TNode>,
}

pub struct TextData {
    pub owner: Document,
    pub parent: Option<TNode>,
    pub data: String,
}

pub struct ElementData {
    pub owner: Document,
    pub parent: Option<TNode>,
    pub tag_name: String,
    pub child_nodes: Vec<TNode>,
    pub attributes: HashMap<String, String>,
    pub dataset: HashMap<String, String>,
    pub listeners: HashMap<String, Vec<Listener>>,
}

pub struct FragmentData {
    pub owner: Document,
    pub node_type: u8,
    pub child_nodes: Vec<TNode>,
}

fn char_len(value: &str) -> usize {
    value.chars().count()
}

fn slice_chars(value: &str, start: usize, end: usize) -> String {
    let chars: Vec<char> = value.chars().collect();
    let from = start.min(chars.len());
    let to = end.min(chars.len()).max(from);
    chars[from..to].iter().collect()
}

pub fn create_document() -> Document {
    let doc = Document {
        data: Rc::new(RefCell::new(DocumentData {
            document_element: None,
            body: None,
        })),
    };
    let html = doc.create_element("html");
    let body = doc.create_element("body");
    html.append_child(&body);
    doc.data.borrow_mut().document_element = Some(html);
    doc.data.borrow_mut().body = Some(body);
    doc
}

impl Document {
    pub fn document_element(&self) -> TNode {
        let node = self.data.borrow().document_element.clone();
        match node {
            Some(node) => node,
            None => {
                assert!(false, "document has no documentElement");
                self.create_element("html")
            }
        }
    }
    pub fn body(&self) -> TNode {
        let node = self.data.borrow().body.clone();
        match node {
            Some(node) => node,
            None => {
                assert!(false, "document has no body");
                self.create_element("body")
            }
        }
    }
    pub fn create_element(&self, tag: &str) -> TNode {
        TNode::Element(Rc::new(RefCell::new(ElementData {
            owner: self.clone(),
            parent: None,
            tag_name: tag.to_string(),
            child_nodes: Vec::new(),
            attributes: HashMap::new(),
            dataset: HashMap::new(),
            listeners: HashMap::new(),
        })))
    }
    pub fn create_text_node(&self, value: &str) -> TNode {
        TNode::Text(Rc::new(RefCell::new(TextData {
            owner: self.clone(),
            parent: None,
            data: value.to_string(),
        })))
    }
    pub fn create_document_fragment(&self) -> TNode {
        TNode::Fragment(Rc::new(RefCell::new(FragmentData {
            owner: self.clone(),
            node_type: 11,
            child_nodes: Vec::new(),
        })))
    }
    pub fn create_tree_walker(&self, root: TNode) -> TreeWalker {
        TreeWalker::new(root)
    }
    pub fn create_range(&self) -> Range {
        Range::new(self.clone())
    }
    pub fn get_element_by_id(&self, id: &str) -> Option<TNode> {
        let root = self.document_element();
        find_by_id_children(&root, id)
    }
    pub fn query_selector_all(&self, selector: &str) -> Vec<TNode> {
        query_all_children(&self.document_element(), selector)
    }
    pub fn query_selector(&self, selector: &str) -> Option<TNode> {
        self.query_selector_all(selector).into_iter().next()
    }
}

fn find_by_id_children(node: &TNode, id: &str) -> Option<TNode> {
    for child in node.child_nodes() {
        if child.node_type() != 1 {
            continue;
        }
        if child.get_attribute("id").as_deref() == Some(id) {
            return Some(child);
        }
        if let Some(found) = find_by_id_children(&child, id) {
            return Some(found);
        }
    }
    None
}

fn query_all_children(node: &TNode, selector: &str) -> Vec<TNode> {
    let mut out = Vec::new();
    for child in node.child_nodes() {
        if child.node_type() != 1 {
            continue;
        }
        if child.matches(selector) {
            out.push(child.clone());
        }
        out.extend(query_all_children(&child, selector));
    }
    out
}

impl TNode {
    pub fn node_type(&self) -> u8 {
        match self {
            TNode::Text(_) => 3,
            TNode::Element(_) => 1,
            TNode::Fragment(data) => data.borrow().node_type,
        }
    }
    pub fn ptr_eq(&self, other: &TNode) -> bool {
        match (self, other) {
            (TNode::Text(a), TNode::Text(b)) => Rc::ptr_eq(a, b),
            (TNode::Element(a), TNode::Element(b)) => Rc::ptr_eq(a, b),
            (TNode::Fragment(a), TNode::Fragment(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
    pub fn parent_node(&self) -> Option<TNode> {
        match self {
            TNode::Text(data) => data.borrow().parent.clone(),
            TNode::Element(data) => data.borrow().parent.clone(),
            TNode::Fragment(_) => None,
        }
    }
    pub fn set_parent(&self, parent: Option<TNode>) {
        match self {
            TNode::Text(data) => data.borrow_mut().parent = parent,
            TNode::Element(data) => data.borrow_mut().parent = parent,
            TNode::Fragment(_) => {}
        }
    }
    pub fn child_nodes(&self) -> Vec<TNode> {
        match self {
            TNode::Text(_) => Vec::new(),
            TNode::Element(data) => data.borrow().child_nodes.clone(),
            TNode::Fragment(data) => data.borrow().child_nodes.clone(),
        }
    }
    pub fn next_sibling(&self) -> Option<TNode> {
        let parent = self.parent_node()?;
        let list = parent.child_nodes();
        let index = list.iter().position(|node| node.ptr_eq(self))?;
        list.get(index + 1).cloned()
    }
    pub fn append_child(&self, child: &TNode) -> TNode {
        self.insert_before(child, None)
    }
    pub fn insert_before(&self, child: &TNode, reference: Option<&TNode>) -> TNode {
        if let Some(parent) = child.parent_node() {
            parent.remove_child(child);
        }
        child.set_parent(Some(self.clone()));
        let index = reference.and_then(|target| {
            self.child_nodes()
                .iter()
                .position(|node| node.ptr_eq(target))
        });
        match self {
            TNode::Element(data) => {
                let mut data = data.borrow_mut();
                match index {
                    Some(index) => data.child_nodes.insert(index, child.clone()),
                    None => data.child_nodes.push(child.clone()),
                }
            }
            TNode::Fragment(data) => {
                let mut data = data.borrow_mut();
                match index {
                    Some(index) => data.child_nodes.insert(index, child.clone()),
                    None => data.child_nodes.push(child.clone()),
                }
            }
            TNode::Text(_) => {}
        }
        child.clone()
    }
    pub fn remove_child(&self, child: &TNode) -> TNode {
        let retain = match self {
            TNode::Element(data) => {
                let mut data = data.borrow_mut();
                data.child_nodes.retain(|node| !node.ptr_eq(child));
                true
            }
            TNode::Fragment(data) => {
                let mut data = data.borrow_mut();
                data.child_nodes.retain(|node| !node.ptr_eq(child));
                true
            }
            TNode::Text(_) => false,
        };
        if retain {
            child.set_parent(None);
        }
        child.clone()
    }
    pub fn text_content(&self) -> String {
        match self {
            TNode::Text(data) => data.borrow().data.clone(),
            TNode::Element(data) => {
                let children = data.borrow().child_nodes.clone();
                children.iter().map(TNode::text_content).collect()
            }
            TNode::Fragment(data) => {
                let children = data.borrow().child_nodes.clone();
                children.iter().map(TNode::text_content).collect()
            }
        }
    }
    pub fn set_text_content(&self, value: &str) {
        match self {
            TNode::Text(data) => data.borrow_mut().data = value.to_string(),
            TNode::Element(data) => {
                let owner = data.borrow().owner.clone();
                let children = data.borrow().child_nodes.clone();
                for child in children {
                    child.set_parent(None);
                }
                data.borrow_mut().child_nodes.clear();
                if !value.is_empty() {
                    let text = owner.create_text_node(value);
                    self.append_child(&text);
                }
            }
            TNode::Fragment(_) => {}
        }
    }
    pub fn set_attribute(&self, name: &str, value: &str) {
        if let TNode::Element(data) = self {
            data.borrow_mut()
                .attributes
                .insert(name.to_string().to_lowercase(), value.to_string());
        }
    }
    pub fn get_attribute(&self, name: &str) -> Option<String> {
        match self {
            TNode::Element(data) => data
                .borrow()
                .attributes
                .get(&name.to_lowercase())
                .cloned(),
            _ => None,
        }
    }
    pub fn has_attribute(&self, name: &str) -> bool {
        match self {
            TNode::Element(data) => data.borrow().attributes.contains_key(&name.to_lowercase()),
            _ => false,
        }
    }
    pub fn dataset_get(&self, key: &str) -> Option<String> {
        match self {
            TNode::Element(data) => data.borrow().dataset.get(key).cloned(),
            _ => None,
        }
    }
    pub fn dataset_set(&self, key: &str, value: &str) {
        if let TNode::Element(data) = self {
            data.borrow_mut().dataset.insert(key.to_string(), value.to_string());
        }
    }
    pub fn text_data(&self) -> Option<TextRef> {
        match self {
            TNode::Text(data) => Some(Rc::clone(data)),
            _ => None,
        }
    }
    pub fn matches(&self, selector: &str) -> bool {
        let tag = match self {
            TNode::Element(data) => data.borrow().tag_name.to_lowercase(),
            _ => return false,
        };
        let re = match Regex::new(
            r#"^([a-zA-Z][\w-]*)?(?:\[([\w-]+)(?:="([^"]*)")?\])?$"#,
        ) {
            Ok(re) => re,
            Err(_) => return false,
        };
        let caps = match re.captures(selector) {
            Some(caps) => caps,
            None => return false,
        };
        if let Some(tag_match) = caps.get(1) {
            if tag_match.as_str().to_lowercase() != tag {
                return false;
            }
        }
        if let Some(attr_match) = caps.get(2) {
            let name = attr_match.as_str();
            if !self.has_attribute(name) {
                return false;
            }
            if let Some(value_match) = caps.get(3) {
                if self.get_attribute(name).as_deref() != Some(value_match.as_str()) {
                    return false;
                }
            }
        }
        true
    }
    pub fn query_selector_all(&self, selector: &str) -> Vec<TNode> {
        query_all_children(self, selector)
    }
    pub fn query_selector(&self, selector: &str) -> Option<TNode> {
        self.query_selector_all(selector).into_iter().next()
    }
    pub fn add_event_listener(&self, event_type: &str, listener: Listener) {
        if let TNode::Element(data) = self {
            data.borrow_mut()
                .listeners
                .entry(event_type.to_string())
                .or_default()
                .push(listener);
        }
    }
    pub fn dispatch_event(&self, event_type: &str) -> bool {
        let event = TextEvent {
            event_type: event_type.to_string(),
            target: self.clone(),
            current_target: RefCell::new(None),
            stopped: Cell::new(false),
        };
        let mut current = Some(self.clone());
        while let Some(node) = current {
            if let TNode::Element(data) = &node {
                let listeners = data
                    .borrow()
                    .listeners
                    .get(event_type)
                    .cloned()
                    .unwrap_or_default();
                *event.current_target.borrow_mut() = Some(node.clone());
                for listener in listeners {
                    (&*listener)(&event);
                }
            }
            if event.stopped.get() {
                break;
            }
            current = node.parent_node();
        }
        true
    }
}


include!("range.rs");

#[cfg(test)]
mod tests;
