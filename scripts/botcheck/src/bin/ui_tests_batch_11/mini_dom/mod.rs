pub mod node;
pub mod parse;
pub mod selector;

#[cfg(test)]
mod tests;

pub use node::{
    append_child, cell_index, cells, class_add, class_contains, class_remove, class_toggle,
    clone_node, click, contains, dispatch_event, first_child, get_bounding_rect, get_dataset,
    has_dataset, inner_html, insert_before, insert_adjacent_element, is_connected, is_inert,
    labels, last_child, next_element_sibling, next_sibling, parent_element, parent_node,
    remove, remove_child, remove_dataset, remove_event_listener, replace_children, replace_with,
    rows, section_row_index, set_dataset, set_inner_html, set_text_content, t_bodies,
    text_content, Event, Listener, Node, NodeRef, Rect, Style,
};
pub use parse::{decode, fragment_from_html, is_void, parse_attributes, parse_into, serialize};
pub use selector::{parse_compound, parse_complex, parse_selector};

use std::cell::RefCell;
use std::rc::Rc;

pub struct Document {
    pub root: NodeRef,
    pub html: NodeRef,
    pub head: NodeRef,
    pub body: NodeRef,
    pub ready_state: String,
}

pub fn create_document() -> Document {
    let root = Rc::new(RefCell::new(Node::new_document()));
    let html = node::new_element(&root, "html");
    let head = node::new_element(&root, "head");
    let body = node::new_element(&root, "body");
    append_child(&root, &html);
    append_child(&html, &head);
    append_child(&html, &body);
    Document {
        root,
        html,
        head,
        body,
        ready_state: "complete".to_string(),
    }
}

impl Document {
    pub fn document_element(&self) -> NodeRef {
        Rc::clone(&self.html)
    }
    pub fn body(&self) -> NodeRef {
        Rc::clone(&self.body)
    }
    pub fn head(&self) -> NodeRef {
        Rc::clone(&self.head)
    }
    pub fn create_element(&self, tag: &str) -> NodeRef {
        node::new_element(&self.root, tag)
    }
    pub fn create_text_node(&self, value: &str) -> NodeRef {
        node::new_text(&self.root, value)
    }
    pub fn create_document_fragment(&self) -> NodeRef {
        let fragment = Rc::new(RefCell::new(Node::new_fragment(Some(&self.root))));
        fragment
    }
    pub fn active_element(&self) -> Option<NodeRef> {
        let cell = match self.root.try_borrow() {
            Ok(data) => Rc::clone(&data.active_element),
            Err(_) => return None,
        };
        let active = cell.borrow().clone();
        active
    }
    pub fn get_element_by_id(&self, id: &str) -> Option<NodeRef> {
        find_by_id(&self.root, id)
    }
    pub fn query_selector_all(&self, selector_text: &str) -> Vec<NodeRef> {
        selector::query_selector_all(&self.html, selector_text)
    }
    pub fn query_selector(&self, selector_text: &str) -> Option<NodeRef> {
        selector::query_selector(&self.html, selector_text)
    }
    pub fn contains(&self, target: &NodeRef) -> bool {
        let mut current = Some(Rc::clone(target));
        while let Some(candidate) = current {
            if Rc::ptr_eq(&candidate, &self.root) {
                return true;
            }
            current = parent_node(&candidate);
        }
        false
    }
    pub fn import_node(&self, target: &NodeRef, deep: bool) -> NodeRef {
        clone_node(target, deep)
    }
}

fn find_by_id(node: &NodeRef, id: &str) -> Option<NodeRef> {
    let children = match node.try_borrow() {
        Ok(data) => data.children.clone(),
        Err(_) => return None,
    };
    for child in children {
        let is_element = match child.try_borrow() {
            Ok(data) => data.node_type == 1,
            Err(_) => false,
        };
        if !is_element {
            continue;
        }
        let matched = child
            .try_borrow()
            .map(|data| data.get_attribute("id").as_deref() == Some(id))
            .unwrap_or(false);
        if matched {
            return Some(child);
        }
        if let Some(found) = find_by_id(&child, id) {
            return Some(found);
        }
    }
    None
}

pub trait NodeExt {
    fn node_type(&self) -> u8;
    fn tag_name(&self) -> String;
    fn id(&self) -> String;
    fn set_id(&self, value: &str);
    fn get_attribute(&self, name: &str) -> Option<String>;
    fn has_attribute(&self, name: &str) -> bool;
    fn set_attribute(&self, name: &str, value: &str);
    fn remove_attribute(&self, name: &str);
    fn class_add(&self, names: &[&str]);
    fn class_remove(&self, names: &[&str]);
    fn class_contains(&self, name: &str) -> bool;
    fn class_toggle(&self, name: &str, force: Option<bool>) -> bool;
    fn dataset_get(&self, key: &str) -> Option<String>;
    fn dataset_set(&self, key: &str, value: &str);
    fn dataset_has(&self, key: &str) -> bool;
    fn dataset_remove(&self, key: &str);
    fn text_content(&self) -> String;
    fn set_text_content(&self, value: &str);
    fn inner_html(&self) -> String;
    fn set_inner_html(&self, value: &str);
    fn children(&self) -> Vec<NodeRef>;
    fn first_child(&self) -> Option<NodeRef>;
    fn last_child(&self) -> Option<NodeRef>;
    fn parent_element(&self) -> Option<NodeRef>;
    fn next_sibling(&self) -> Option<NodeRef>;
    fn next_element_sibling(&self) -> Option<NodeRef>;
    fn append_child(&self, child: &NodeRef) -> NodeRef;
    fn insert_before(&self, child: &NodeRef, reference: Option<&NodeRef>) -> NodeRef;
    fn remove_child(&self, child: &NodeRef);
    fn replace_children(&self, nodes: &[NodeRef]);
    fn remove(&self);
    fn replace_with(&self, replacement: &NodeRef);
    fn insert_adjacent_element(&self, position: &str, new_node: &NodeRef) -> Option<NodeRef>;
    fn clone_node(&self, deep: bool) -> NodeRef;
    fn matches(&self, selector_text: &str) -> bool;
    fn closest(&self, selector_text: &str) -> Option<NodeRef>;
    fn contains(&self, target: &NodeRef) -> bool;
    fn query_selector_all(&self, selector_text: &str) -> Vec<NodeRef>;
    fn query_selector(&self, selector_text: &str) -> Option<NodeRef>;
    fn add_event_listener(&self, event_type: &str, listener: Listener);
    fn remove_event_listener(&self, event_type: &str, listener: &Listener);
    fn dispatch_event(&self, event_type: &str) -> bool;
    fn click(&self) -> bool;
    fn is_inert(&self) -> bool;
    fn focus(&self) -> bool;
    fn blur(&self);
    fn scroll_into_view(&self);
    fn get_bounding_rect(&self) -> Rect;
    fn set_rect(&self, rect: Rect);
    fn is_connected(&self) -> bool;
    fn style(&self, name: &str) -> String;
    fn set_style(&self, name: &str, value: &str);
    fn remove_style(&self, name: &str);
    fn value(&self) -> String;
    fn set_value(&self, value: &str);
    fn hidden(&self) -> bool;
    fn set_hidden(&self, hidden: bool);
    fn labels(&self) -> Vec<NodeRef>;
    fn t_bodies(&self) -> Vec<NodeRef>;
    fn rows(&self) -> Vec<NodeRef>;
    fn cells(&self) -> Vec<NodeRef>;
    fn section_row_index(&self) -> i32;
    fn cell_index(&self) -> i32;
}

impl NodeExt for NodeRef {
    fn node_type(&self) -> u8 {
        self.borrow().node_type
    }
    fn tag_name(&self) -> String {
        self.borrow().tag_name.clone()
    }
    fn id(&self) -> String {
        self.borrow().get_attribute("id").unwrap_or_default()
    }
    fn set_id(&self, value: &str) {
        self.borrow_mut().set_attribute("id", value);
    }
    fn get_attribute(&self, name: &str) -> Option<String> {
        self.borrow().get_attribute(name)
    }
    fn has_attribute(&self, name: &str) -> bool {
        self.borrow().has_attribute(name)
    }
    fn set_attribute(&self, name: &str, value: &str) {
        self.borrow_mut().set_attribute(name, value);
    }
    fn remove_attribute(&self, name: &str) {
        self.borrow_mut().remove_attribute(name);
    }
    fn class_add(&self, names: &[&str]) {
        class_add(self, names);
    }
    fn class_remove(&self, names: &[&str]) {
        class_remove(self, names);
    }
    fn class_contains(&self, name: &str) -> bool {
        class_contains(self, name)
    }
    fn class_toggle(&self, name: &str, force: Option<bool>) -> bool {
        class_toggle(self, name, force)
    }
    fn dataset_get(&self, key: &str) -> Option<String> {
        get_dataset(self, key)
    }
    fn dataset_set(&self, key: &str, value: &str) {
        set_dataset(self, key, value);
    }
    fn dataset_has(&self, key: &str) -> bool {
        has_dataset(self, key)
    }
    fn dataset_remove(&self, key: &str) {
        remove_dataset(self, key);
    }
    fn text_content(&self) -> String {
        text_content(self)
    }
    fn set_text_content(&self, value: &str) {
        set_text_content(self, value);
    }
    fn inner_html(&self) -> String {
        inner_html(self)
    }
    fn set_inner_html(&self, value: &str) {
        set_inner_html(self, value);
    }
    fn children(&self) -> Vec<NodeRef> {
        self.borrow().children.clone()
    }
    fn first_child(&self) -> Option<NodeRef> {
        first_child(self)
    }
    fn last_child(&self) -> Option<NodeRef> {
        last_child(self)
    }
    fn parent_element(&self) -> Option<NodeRef> {
        parent_element(self)
    }
    fn next_sibling(&self) -> Option<NodeRef> {
        next_sibling(self)
    }
    fn next_element_sibling(&self) -> Option<NodeRef> {
        next_element_sibling(self)
    }
    fn append_child(&self, child: &NodeRef) -> NodeRef {
        append_child(self, child)
    }
    fn insert_before(&self, child: &NodeRef, reference: Option<&NodeRef>) -> NodeRef {
        insert_before(self, child, reference)
    }
    fn remove_child(&self, child: &NodeRef) {
        remove_child(self, child);
    }
    fn replace_children(&self, nodes: &[NodeRef]) {
        replace_children(self, nodes);
    }
    fn remove(&self) {
        remove(self);
    }
    fn replace_with(&self, replacement: &NodeRef) {
        replace_with(self, replacement);
    }
    fn insert_adjacent_element(&self, position: &str, new_node: &NodeRef) -> Option<NodeRef> {
        insert_adjacent_element(self, position, new_node)
    }
    fn clone_node(&self, deep: bool) -> NodeRef {
        clone_node(self, deep)
    }
    fn matches(&self, selector_text: &str) -> bool {
        selector::matches(self, selector_text)
    }
    fn closest(&self, selector_text: &str) -> Option<NodeRef> {
        selector::closest(self, selector_text)
    }
    fn contains(&self, target: &NodeRef) -> bool {
        contains(self, target)
    }
    fn query_selector_all(&self, selector_text: &str) -> Vec<NodeRef> {
        selector::query_selector_all(self, selector_text)
    }
    fn query_selector(&self, selector_text: &str) -> Option<NodeRef> {
        selector::query_selector(self, selector_text)
    }
    fn add_event_listener(&self, event_type: &str, listener: Listener) {
        node::add_event_listener(self, event_type, listener);
    }
    fn remove_event_listener(&self, event_type: &str, listener: &Listener) {
        remove_event_listener(self, event_type, listener);
    }
    fn dispatch_event(&self, event_type: &str) -> bool {
        dispatch_event(self, event_type)
    }
    fn click(&self) -> bool {
        click(self)
    }
    fn is_inert(&self) -> bool {
        is_inert(self)
    }
    fn focus(&self) -> bool {
        node::focus(self)
    }
    fn blur(&self) {
        node::blur(self);
    }
    fn scroll_into_view(&self) {}
    fn get_bounding_rect(&self) -> Rect {
        get_bounding_rect(self)
    }
    fn set_rect(&self, rect: Rect) {
        self.borrow_mut().rect = rect;
    }
    fn is_connected(&self) -> bool {
        is_connected(self)
    }
    fn style(&self, name: &str) -> String {
        self.borrow().style.get_property_value(name)
    }
    fn set_style(&self, name: &str, value: &str) {
        self.borrow_mut().style.set_property(name, value);
    }
    fn remove_style(&self, name: &str) {
        self.borrow_mut().style.remove_property(name);
    }
    fn value(&self) -> String {
        self.borrow().value.clone()
    }
    fn set_value(&self, value: &str) {
        self.borrow_mut().value = value.to_string();
    }
    fn hidden(&self) -> bool {
        self.borrow().hidden
    }
    fn set_hidden(&self, hidden: bool) {
        self.borrow_mut().hidden = hidden;
    }
    fn labels(&self) -> Vec<NodeRef> {
        labels(self)
    }
    fn t_bodies(&self) -> Vec<NodeRef> {
        t_bodies(self)
    }
    fn rows(&self) -> Vec<NodeRef> {
        rows(self)
    }
    fn cells(&self) -> Vec<NodeRef> {
        cells(self)
    }
    fn section_row_index(&self) -> i32 {
        section_row_index(self)
    }
    fn cell_index(&self) -> i32 {
        cell_index(self)
    }
}
