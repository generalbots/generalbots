use super::support::{read, require_text};
use regex::Regex;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

pub(crate) type NodeRef = Rc<RefCell<StreamNode>>;

pub(crate) struct StreamNode {
    tag: String,
    class: String,
    text: String,
    children: Vec<NodeRef>,
    parent: Option<Weak<RefCell<StreamNode>>>,
}

fn new_node(tag: &str, class: &str, text: &str) -> NodeRef {
    Rc::new(RefCell::new(StreamNode {
        tag: tag.to_uppercase(),
        class: class.to_string(),
        text: text.to_string(),
        children: Vec::new(),
        parent: None,
    }))
}

fn set_children(parent: &NodeRef, children: Vec<NodeRef>) {
    for child in &children {
        attach(child, parent);
    }
    parent.borrow_mut().children = children;
}

fn attach(node: &NodeRef, parent: &NodeRef) {
    let children = node.borrow().children.clone();
    node.borrow_mut().parent = Some(Rc::downgrade(parent));
    for child in children {
        attach(&child, node);
    }
}

fn remove_child(parent: &NodeRef, child: &NodeRef) {
    let position = parent
        .borrow()
        .children
        .iter()
        .position(|candidate| Rc::ptr_eq(candidate, child));
    if let Some(index) = position {
        parent.borrow_mut().children.remove(index);
    }
    child.borrow_mut().parent = None;
}

fn append_child(parent: &NodeRef, child: &NodeRef) {
    attach(child, parent);
    parent.borrow_mut().children.push(child.clone());
}

fn insert_before(parent: &NodeRef, child: &NodeRef, anchor: &NodeRef) {
    let position = parent
        .borrow()
        .children
        .iter()
        .position(|candidate| Rc::ptr_eq(candidate, anchor));
    match position {
        Some(index) => {
            attach(child, parent);
            parent.borrow_mut().children.insert(index, child.clone());
        }
        None => append_child(parent, child),
    }
}

fn is_child_of(node: &NodeRef, parent: &NodeRef) -> bool {
    match node.borrow().parent.as_ref().and_then(|weak| weak.upgrade()) {
        Some(actual) => Rc::ptr_eq(&actual, parent),
        None => false,
    }
}

fn signature(node: &NodeRef) -> String {
    let borrowed = node.borrow();
    let mut out = format!("<{}", borrowed.tag);
    if !borrowed.class.is_empty() {
        out.push_str(&format!(" class=\"{}\"", borrowed.class));
    }
    out.push('>');
    out.push_str(&borrowed.text);
    for child in &borrowed.children {
        out.push_str(&signature(child));
    }
    out.push_str(&format!("</{}>", borrowed.tag));
    out
}

fn can_recurse(current: &NodeRef, desired: &NodeRef) -> bool {
    let cur = current.borrow();
    let des = desired.borrow();
    if cur.tag != des.tag {
        return false;
    }
    matches!(
        cur.tag.as_str(),
        "UL" | "OL" | "BLOCKQUOTE" | "TABLE" | "THEAD" | "TBODY" | "TR" | "DL"
    )
}

fn reconcile_nodes(
    container: &NodeRef,
    current: &[NodeRef],
    desired: &[NodeRef],
    anchor: Option<&NodeRef>,
) {
    let mut common = 0usize;
    while common < current.len() && common < desired.len() {
        let cur = &current[common];
        let des = &desired[common];
        if signature(cur) == signature(des) {
            common += 1;
            continue;
        }
        if can_recurse(cur, des) {
            let cur_children = cur.borrow().children.clone();
            let des_children = des.borrow().children.clone();
            reconcile_nodes(cur, &cur_children, &des_children, None);
            common += 1;
            continue;
        }
        break;
    }
    for index in (common..current.len()).rev() {
        remove_child(container, &current[index]);
    }
    for node in &desired[common..] {
        match anchor {
            Some(anchor_node) if is_child_of(anchor_node, container) => {
                insert_before(container, node, anchor_node);
            }
            _ => append_child(container, node),
        }
    }
}

fn inline_text(value: &str) -> String {
    let bold = match Regex::new(r"\*\*([^*]+)\*\*") {
        Ok(regex) => regex.replace_all(value, "$1").to_string(),
        Err(_) => value.to_string(),
    };
    match Regex::new(r"`([^`]+)`") {
        Ok(regex) => regex.replace_all(&bold, "$1").to_string(),
        Err(_) => bold,
    }
}

fn is_list_line(line: &str) -> bool {
    let trimmed = line.trim_start();
    let mut chars = trimmed.chars();
    match (chars.next(), chars.next()) {
        (Some('-') | Some('*'), Some(next)) if next.is_whitespace() => true,
        _ => false,
    }
}

fn strip_list_marker(line: &str) -> String {
    let trimmed = line.trim_start();
    let mut chars = trimmed.chars();
    let _ = chars.next();
    let _ = chars.next();
    chars.as_str().to_string()
}

fn parse_code(block: &str) -> String {
    let trimmed = block.trim();
    let after_open = match trimmed.find('\n') {
        Some(index) => &trimmed[index + 1..],
        None => "",
    };
    let without_close = match after_open.strip_suffix("```") {
        Some(rest) => rest,
        None => after_open,
    };
    without_close.trim_end_matches('\n').to_string()
}

fn parse_blocks(text: &str) -> Vec<NodeRef> {
    let normalized = text.replace("\r\n", "\n");
    let splitter = match Regex::new(r"\n{2,}") {
        Ok(regex) => regex,
        Err(_) => return Vec::new(),
    };
    let mut result = Vec::new();
    for block in splitter.split(&normalized) {
        if block.trim().is_empty() {
            continue;
        }
        if block.trim_start().starts_with("```") {
            let pre = new_node("pre", "", &parse_code(block));
            let code = new_node("code", "", "");
            set_children(&pre, vec![code]);
            result.push(pre);
            continue;
        }
        let lines: Vec<&str> = block.split('\n').collect();
        if lines.iter().any(|line| is_list_line(line)) {
            let list = new_node("ul", "", "");
            let items: Vec<NodeRef> = lines
                .iter()
                .filter(|line| is_list_line(line))
                .map(|line| new_node("li", "", &inline_text(&strip_list_marker(line))))
                .collect();
            set_children(&list, items);
            result.push(list);
            continue;
        }
        result.push(new_node("p", "", &inline_text(block)));
    }
    result
}

pub(crate) struct StreamView {
    content: NodeRef,
    selection: Option<NodeRef>,
    prefix_count: Option<usize>,
}

impl StreamView {
    pub(crate) fn new() -> Self {
        let content = new_node("div", "message-content bot-message", "");
        Self {
            content,
            selection: None,
            prefix_count: None,
        }
    }

    pub(crate) fn update(&mut self, text: &str, reasoning: &str) {
        let desired_prefix: Vec<NodeRef> = if reasoning.trim().is_empty() {
            Vec::new()
        } else {
            vec![new_node("details", "thinking-section", reasoning)]
        };
        let desired_body = parse_blocks(text);
        let current = self.content.borrow().children.clone();
        let total = current.len();
        let prefix_len = match self.prefix_count {
            Some(count) => count.min(total),
            None => {
                let mut structural = 0usize;
                for node in &current {
                    let borrowed = node.borrow();
                    let is_thinking = borrowed
                        .class
                        .split_whitespace()
                        .any(|class| class == "thinking-section" || class == "gb-tool-card");
                    if is_thinking {
                        structural += 1;
                    } else {
                        break;
                    }
                }
                if structural > 0 {
                    structural
                } else {
                    let mut matched = 0usize;
                    while matched < desired_prefix.len()
                        && matched < current.len()
                        && signature(&current[matched]) == signature(&desired_prefix[matched])
                    {
                        matched += 1;
                    }
                    if matched == desired_prefix.len() {
                        matched
                    } else {
                        0
                    }
                }
            }
        };
        let current_prefix: Vec<NodeRef> = current[..prefix_len].to_vec();
        let current_body: Vec<NodeRef> = current[prefix_len..].to_vec();
        let body_anchor = current_body.first().cloned();
        reconcile_nodes(&self.content, &current_prefix, &desired_prefix, body_anchor.as_ref());
        reconcile_nodes(&self.content, &current_body, &desired_body, None);
        self.prefix_count = Some(desired_prefix.len());
        if let Some(selected) = self.selection.clone() {
            if !self.is_connected(&selected) {
                self.selection = None;
            }
        }
    }

    pub(crate) fn select(&mut self, node: NodeRef) {
        self.selection = Some(node);
    }

    pub(crate) fn selected(&self) -> String {
        match &self.selection {
            Some(node) if self.is_connected(node) => text_content(node),
            _ => String::new(),
        }
    }

    pub(crate) fn is_connected(&self, node: &NodeRef) -> bool {
        let mut current = Some(node.clone());
        while let Some(candidate) = current {
            if Rc::ptr_eq(&candidate, &self.content) {
                return true;
            }
            current = candidate
                .borrow()
                .parent
                .as_ref()
                .and_then(|weak| weak.upgrade());
        }
        false
    }

    pub(crate) fn paragraphs(&self) -> Vec<NodeRef> {
        descendants(&self.content, "P")
    }

    pub(crate) fn query_tag(&self, tag: &str) -> Option<NodeRef> {
        descendants(&self.content, tag).into_iter().next()
    }

    pub(crate) fn query_class(&self, class: &str) -> Option<NodeRef> {
        let mut stack = vec![self.content.clone()];
        while let Some(node) = stack.pop() {
            let children = node.borrow().children.clone();
            let is_match = node
                .borrow()
                .class
                .split_whitespace()
                .any(|candidate| candidate == class);
            if is_match {
                return Some(node);
            }
            for child in children.into_iter().rev() {
                stack.push(child);
            }
        }
        None
    }
}

pub(crate) fn descendants(root: &NodeRef, tag: &str) -> Vec<NodeRef> {
    let mut out = Vec::new();
    let root_children = root.borrow().children.clone();
    let mut stack: Vec<NodeRef> = root_children.into_iter().rev().collect();
    while let Some(node) = stack.pop() {
        let matches = node.borrow().tag == tag;
        if matches {
            out.push(node.clone());
        }
        let children = node.borrow().children.clone();
        for child in children.into_iter().rev() {
            stack.push(child);
        }
    }
    out
}

pub(crate) fn text_content(node: &NodeRef) -> String {
    let borrowed = node.borrow();
    if !borrowed.text.is_empty() {
        return borrowed.text.clone();
    }
    borrowed
        .children
        .iter()
        .map(text_content)
        .collect::<Vec<String>>()
        .join("")
}

