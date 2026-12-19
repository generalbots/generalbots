use super::docs_structure_dom::{
    block_for, build_node, insert_sibling, matches_snapshot, node_at, replace_node_at, root_with,
    sibling_path, snapshot, Node,
};
use regex::Regex;
use serde_json::{json, Value};

#[derive(Clone, Debug)]
pub(crate) struct CollabEdit {
    pub(crate) position: usize,
    pub(crate) content: String,
    pub(crate) length: usize,
    pub(crate) remove_length: usize,
    pub(crate) format: String,
}

fn structure_payload(
    article: &Node,
    input_type: &str,
    selection_start: usize,
) -> Option<CollabEdit> {
    let format = match input_type {
        "insertParagraph" => "paragraph",
        "insertLineBreak" => "lineBreak",
        _ => return None,
    };
    let text = article.text_content();
    let text_len = text.len();
    let position = selection_start.min(text_len);
    if format == "lineBreak" {
        let lookup = position.min(text_len.saturating_sub(1));
        let block = block_for(article, lookup, false)?;
        let snapshot = snapshot(node_at(article, &block)?);
        return Some(CollabEdit {
            position,
            content: json!({ "block": snapshot }).to_string(),
            length: 0,
            remove_length: 0,
            format: format.to_string(),
        });
    }
    let mut first = if position > 0 {
        block_for(article, position - 1, false)
    } else {
        None
    };
    let mut second = if position < text_len {
        block_for(article, position, true)
    } else {
        None
    };
    if first.is_none() {
        if let Some(second_path) = &second {
            first = sibling_path(article, second_path, false);
        }
    }
    if second.is_none() {
        if let Some(first_path) = &first {
            second = sibling_path(article, first_path, true);
        }
    }
    let (first_path, second_path) = match (first, second) {
        (Some(a), Some(b)) if a != b => (a, b),
        _ => return None,
    };
    let first_snapshot = snapshot(node_at(article, &first_path)?);
    let second_snapshot = snapshot(node_at(article, &second_path)?);
    Some(CollabEdit {
        position,
        content: json!({ "first": first_snapshot, "second": second_snapshot }).to_string(),
        length: 0,
        remove_length: 0,
        format: format.to_string(),
    })
}

fn apply_structure_edit(article: &mut Node, msg: &CollabEdit) -> bool {
    let payload: Value = match serde_json::from_str(&msg.content) {
        Ok(value) => value,
        Err(_) => return false,
    };
    let text = article.text_content();
    let lookup = msg.position.min(text.len().saturating_sub(1));
    if msg.format == "lineBreak" {
        let block = match block_for(article, lookup, false) {
            Some(path) => path,
            None => return false,
        };
        let wanted = match payload.get("block") {
            Some(value) => value.clone(),
            None => return false,
        };
        if node_at(article, &block)
            .map(|node| matches_snapshot(node, &wanted))
            .unwrap_or(false)
        {
            return true;
        }
        let fresh = match build_node(&wanted) {
            Some(node) => node,
            None => return false,
        };
        return replace_node_at(article, &block, fresh);
    }
    if msg.format != "paragraph" {
        return false;
    }
    let target = match block_for(article, lookup, false) {
        Some(path) => path,
        None => return false,
    };
    let first_snapshot = match payload.get("first") {
        Some(value) => value.clone(),
        None => return false,
    };
    let second_snapshot = payload.get("second").cloned();
    let target_matches_first = node_at(article, &target)
        .map(|node| matches_snapshot(node, &first_snapshot))
        .unwrap_or(false);
    let next_path = sibling_path(article, &target, true);
    let next_matches_second = match &second_snapshot {
        Some(second) => next_path
            .as_ref()
            .and_then(|path| node_at(article, path))
            .map(|node| matches_snapshot(node, second))
            .unwrap_or(false),
        None => true,
    };
    if target_matches_first && next_matches_second {
        return true;
    }
    let target_matches_second = second_snapshot
        .as_ref()
        .map(|second| {
            node_at(article, &target)
                .map(|node| matches_snapshot(node, second))
                .unwrap_or(false)
        })
        .unwrap_or(false);
    let prev_path = sibling_path(article, &target, false);
    let prev_matches_first = prev_path
        .as_ref()
        .and_then(|path| node_at(article, path))
        .map(|node| matches_snapshot(node, &first_snapshot))
        .unwrap_or(false);
    if target_matches_second && prev_matches_first {
        return true;
    }
    let first_el = match build_node(&first_snapshot) {
        Some(node) => node,
        None => return false,
    };
    let second_el = match &second_snapshot {
        Some(second) => match build_node(second) {
            Some(node) => Some(node),
            None => return false,
        },
        None => None,
    };
    if second_snapshot.is_some() && target_matches_second {
        if let Some(prev) = prev_path {
            if !replace_node_at(article, &prev, first_el) {
                return false;
            }
        } else if !insert_sibling(article, &target, false, first_el) {
            return false;
        }
        let second_el = match second_el {
            Some(node) => node,
            None => return false,
        };
        return replace_node_at(article, &target, second_el);
    }
    if !replace_node_at(article, &target, first_el) {
        return false;
    }
    if let Some(second_el) = second_el {
        return insert_sibling(article, &target, true, second_el);
    }
    true
}

pub(crate) struct DocHarness {
    pub(crate) root: Node,
    pub(crate) edits: Vec<CollabEdit>,
    pub(crate) connected: bool,
}

impl DocHarness {
    pub(crate) fn new(html: &str) -> Self {
        Self {
            root: root_with(html),
            edits: Vec::new(),
            connected: true,
        }
    }

    pub(crate) fn html(&self) -> String {
        self.root
            .children
            .iter()
            .map(Node::serialize)
            .collect::<Vec<String>>()
            .join("")
    }

    pub(crate) fn text(&self) -> String {
        self.root.text_content()
    }

    pub(crate) fn press(&mut self, key: &str, after_html: &str, position: usize) {
        self.root = root_with(after_html);
        if !self.connected {
            return;
        }
        let input_type = if key == "Enter" {
            "insertParagraph"
        } else {
            "insertLineBreak"
        };
        if let Some(edit) = structure_payload(&self.root, input_type, position) {
            self.edits.push(edit);
        }
    }

    pub(crate) fn type_text(&mut self, after_html: &str, content: &str, position: usize) -> Option<CollabEdit> {
        self.root = root_with(after_html);
        if !self.connected {
            return None;
        }
        let edit = CollabEdit {
            position,
            content: content.to_string(),
            length: content.len(),
            remove_length: 0,
            format: String::new(),
        };
        self.edits.push(edit.clone());
        Some(edit)
    }
}

pub(crate) fn deliver(author: &mut DocHarness, peer: &mut DocHarness, repeat: usize) -> Vec<CollabEdit> {
    let sent = std::mem::take(&mut author.edits);
    for _ in 0..repeat {
        for edit in &sent {
            apply_structure_edit(&mut peer.root, edit);
        }
    }
    sent
}

pub(crate) fn replay(html: &str, edit: &CollabEdit) -> String {
    let mut peer = DocHarness::new(html);
    apply_structure_edit(&mut peer.root, edit);
    peer.html()
}

pub(crate) fn tag_count(html: &str, tag: &str) -> usize {
    let pattern = format!("<{}\\b", regex::escape(tag));
    Regex::new(&pattern)
        .map(|re| re.find_iter(html).count())
        .unwrap_or(0)
}
