use std::cell::RefCell;
use std::rc::Rc;

use regex::Regex;

use super::node::{append_child, new_element, new_text, NodeRef};

pub fn is_void(tag: &str) -> bool {
    matches!(
        tag,
        "area" | "base" | "br" | "col" | "embed" | "hr" | "img" | "input" | "link" | "meta"
            | "param" | "source" | "track" | "wbr" | "line" | "circle" | "path" | "rect"
            | "polyline" | "polygon" | "stop" | "ellipse" | "use"
    )
}

pub fn decode(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

pub fn parse_attributes(raw: &str) -> Vec<(String, String)> {
    let re = match Regex::new(
        r#"([^\s=/>]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+)))?"#,
    ) {
        Ok(re) => re,
        Err(_) => return Vec::new(),
    };
    let mut out: Vec<(String, String)> = Vec::new();
    for caps in re.captures_iter(raw) {
        let name = caps
            .get(1)
            .map(|m| m.as_str().to_ascii_lowercase())
            .unwrap_or_default();
        if name.is_empty() || name == "/" {
            continue;
        }
        let value = if let Some(m) = caps.get(2) {
            decode(m.as_str())
        } else if let Some(m) = caps.get(3) {
            decode(m.as_str())
        } else if let Some(m) = caps.get(4) {
            decode(m.as_str())
        } else {
            String::new()
        };
        if let Some(existing) = out.iter_mut().find(|(key, _)| key.as_str() == name.as_str()) {
            existing.1 = value;
        } else {
            out.push((name, value));
        }
    }
    out
}

fn owner_of(parent: &NodeRef) -> Option<NodeRef> {
    let data = match parent.try_borrow() {
        Ok(data) => data,
        Err(_) => return None,
    };
    if data.node_type == 9 {
        return Some(Rc::clone(parent));
    }
    data.owner.as_ref().and_then(|weak| weak.upgrade())
}

pub fn parse_into(parent: &NodeRef, html: &str) {
    let doc = owner_of(parent);
    let tag_re = match Regex::new(r"^<\s*(/?)\s*([a-zA-Z][\w:-]*)([^>]*)>") {
        Ok(re) => re,
        Err(_) => return,
    };
    let mut stack: Vec<NodeRef> = vec![Rc::clone(parent)];
    let mut index = 0_usize;
    while index < html.len() {
        let next_lt = html[index..].find('<').map(|offset| index + offset);
        let lt = match next_lt {
            Some(lt) => lt,
            None => {
                add_text(&stack, &doc, &html[index..]);
                break;
            }
        };
        if lt > index {
            add_text(&stack, &doc, &html[index..lt]);
        }
        if html[lt..].starts_with("<!--") {
            index = match html[lt + 4..].find("-->") {
                Some(end) => lt + 4 + end + 3,
                None => html.len(),
            };
            continue;
        }
        if html[lt..].starts_with("<!") {
            index = match html[lt..].find('>') {
                Some(end) => lt + end + 1,
                None => html.len(),
            };
            continue;
        }
        let rest = &html[lt..];
        let caps = match tag_re.captures(rest) {
            Some(caps) => caps,
            None => {
                add_text(&stack, &doc, "<");
                index = lt + 1;
                continue;
            }
        };
        let whole = caps.get(0).map(|m| m.as_str()).unwrap_or("");
        let closing = caps.get(1).map(|m| !m.as_str().is_empty()).unwrap_or(false);
        let tag = caps
            .get(2)
            .map(|m| m.as_str().to_ascii_lowercase())
            .unwrap_or_default();
        let raw = caps.get(3).map(|m| m.as_str()).unwrap_or("");
        index = lt + whole.len();
        if closing {
            if let Some(level) = stack
                .iter()
                .rposition(|node| {
                    node.try_borrow()
                        .map(|data| data.tag_name.to_ascii_lowercase() == tag)
                        .unwrap_or(false)
                })
            {
                if level > 0 {
                    stack.truncate(level);
                }
            }
            continue;
        }
        let element = match doc.as_ref() {
            Some(doc) => new_element(doc, &tag),
            None => super::node::new_orphan_element(&tag),
        };
        let attrs = parse_attributes(raw);
        {
            let mut data = match element.try_borrow_mut() {
                Ok(data) => data,
                Err(_) => continue,
            };
            for (name, value) in attrs {
                data.set_attribute(&name, &value);
            }
        }
        let parent_node = stack.last().cloned();
        if let Some(parent_node) = parent_node {
            append_child(&parent_node, &element);
        }
        let self_closing = raw.trim_end().ends_with('/');
        if !is_void(&tag) && !self_closing {
            stack.push(element);
        }
    }
}

fn add_text(stack: &[NodeRef], doc: &Option<NodeRef>, raw: &str) {
    if raw.is_empty() {
        return;
    }
    let parent = match stack.last() {
        Some(parent) => parent,
        None => return,
    };
    let text = match doc.as_ref() {
        Some(doc) => new_text(doc, &decode(raw)),
        None => super::node::new_orphan_text(&decode(raw)),
    };
    append_child(parent, &text);
}

pub fn serialize(node: &NodeRef) -> String {
    let data = match node.try_borrow() {
        Ok(data) => data,
        Err(_) => return String::new(),
    };
    if data.node_type == 3 {
        return data.node_value.clone();
    }
    let mut attrs = String::new();
    for (name, value) in &data.attributes {
        attrs.push_str(&format!(" {}=\"{}\"", name, value.replace('"', "&quot;")));
    }
    let tag = data.tag_name.to_ascii_lowercase();
    if is_void(&tag) {
        return format!("<{tag}{attrs}>");
    }
    let mut children = String::new();
    for child in &data.children {
        children.push_str(&serialize(child));
    }
    format!("<{tag}{attrs}>{children}</{tag}>")
}

pub fn fragment_from_html(doc: &NodeRef, html: &str) -> NodeRef {
    let fragment = Rc::new(RefCell::new(super::node::Node::new_fragment(Some(doc))));
    parse_into(&fragment, html);
    fragment
}
