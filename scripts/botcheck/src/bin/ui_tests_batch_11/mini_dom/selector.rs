use std::rc::Rc;

use super::node::{parent_element, NodeRef};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttrMatch {
    pub name: String,
    pub value: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Compound {
    pub tag: Option<String>,
    pub id: Option<String>,
    pub classes: Vec<String>,
    pub attrs: Vec<AttrMatch>,
}

pub fn parse_compound(part: &str) -> Compound {
    let mut compound = Compound {
        tag: None,
        id: None,
        classes: Vec::new(),
        attrs: Vec::new(),
    };
    let bytes = part.as_bytes();
    let mut index = 0;
    if index < bytes.len() && bytes[index].is_ascii_alphabetic() {
        let start = index;
        while index < bytes.len()
            && (bytes[index].is_ascii_alphanumeric() || bytes[index] == b'_' || bytes[index] == b'-')
        {
            index += 1;
        }
        compound.tag = Some(part[start..index].to_ascii_lowercase());
    }
    while index < bytes.len() {
        let ch = bytes[index] as char;
        if ch == '.' || ch == '#' {
            let rest = &part[index..];
            let mut end = 1;
            let rbytes = rest.as_bytes();
            while end < rbytes.len()
                && (rbytes[end].is_ascii_alphanumeric()
                    || rbytes[end] == b'_'
                    || rbytes[end] == b'-')
            {
                end += 1;
            }
            if end == 1 {
                index += 1;
                continue;
            }
            let name = rest[1..end].to_string();
            if ch == '.' {
                compound.classes.push(name);
            } else {
                compound.id = Some(name);
            }
            index += end;
            continue;
        }
        if ch == '[' {
            let mut end = index + 1;
            let mut quoted: Option<u8> = None;
            while end < bytes.len() {
                let c = bytes[end];
                if let Some(q) = quoted {
                    if c == q {
                        quoted = None;
                    }
                } else if c == b'"' || c == b'\'' {
                    quoted = Some(c);
                } else if c == b']' {
                    break;
                }
                end += 1;
            }
            let body = &part[index + 1..end.min(part.len())];
            match body.find('=') {
                None => compound.attrs.push(AttrMatch {
                    name: body.trim().to_ascii_lowercase(),
                    value: None,
                }),
                Some(eq) => {
                    let mut value = body[eq + 1..].trim().to_string();
                    if (value.starts_with('"') && value.ends_with('"'))
                        || (value.starts_with('\'') && value.ends_with('\''))
                    {
                        if value.len() >= 2 {
                            value = value[1..value.len() - 1].to_string();
                        }
                    }
                    compound.attrs.push(AttrMatch {
                        name: body[..eq].trim().to_ascii_lowercase(),
                        value: Some(value),
                    });
                }
            }
            index = end + 1;
            continue;
        }
        index += 1;
    }
    compound
}

fn split_top_level(selector: &str, comma: bool) -> Vec<String> {
    let mut parts = Vec::new();
    let mut buffer = String::new();
    let mut depth = 0_i32;
    let mut quoted: Option<char> = None;
    for ch in selector.trim().chars() {
        if let Some(q) = quoted {
            buffer.push(ch);
            if ch == q {
                quoted = None;
            }
            continue;
        }
        if ch == '"' || ch == '\'' {
            quoted = Some(ch);
            buffer.push(ch);
            continue;
        }
        if ch == '[' {
            depth += 1;
        } else if ch == ']' {
            depth -= 1;
        }
        let is_separator = if comma {
            ch == ',' && depth == 0
        } else {
            ch.is_whitespace() && depth == 0
        };
        if is_separator {
            if comma {
                parts.push(buffer.clone());
                buffer.clear();
            } else if !buffer.is_empty() {
                parts.push(buffer.clone());
                buffer.clear();
            }
            continue;
        }
        buffer.push(ch);
    }
    if comma {
        if !buffer.trim().is_empty() {
            parts.push(buffer);
        }
    } else if !buffer.is_empty() {
        parts.push(buffer);
    }
    parts
}

pub fn parse_complex(selector: &str) -> Vec<Compound> {
    split_top_level(selector, false)
        .iter()
        .map(|part| parse_compound(part))
        .collect()
}

pub fn parse_selector(selector: &str) -> Vec<Vec<Compound>> {
    split_top_level(selector, true)
        .iter()
        .filter(|part| !part.trim().is_empty())
        .map(|part| parse_complex(part))
        .collect()
}

fn compound_matches(node: &NodeRef, compound: &Compound) -> bool {
    let data = match node.try_borrow() {
        Ok(data) => data,
        Err(_) => return false,
    };
    if let Some(tag) = &compound.tag {
        if !data.tag_name.eq_ignore_ascii_case(tag.as_str()) {
            return false;
        }
    }
    if let Some(id) = &compound.id {
        if data.get_attribute("id").as_deref() != Some(id.as_str()) {
            return false;
        }
    }
    for class_name in &compound.classes {
        let classes = data.class_list();
        if !classes.iter().any(|name| name == class_name) {
            return false;
        }
    }
    for attr in &compound.attrs {
        match data.get_attribute(&attr.name) {
            None => return false,
            Some(actual) => {
                if let Some(expected) = &attr.value {
                    if actual.as_str() != expected.as_str() {
                        return false;
                    }
                }
            }
        }
    }
    true
}

fn complex_matches(node: &NodeRef, complex: &[Compound]) -> bool {
    if complex.is_empty() {
        return false;
    }
    let mut index = complex.len() - 1;
    if !compound_matches(node, &complex[index]) {
        return false;
    }
    if index == 0 {
        return true;
    }
    index -= 1;
    let mut current = parent_element(node);
    while let Some(parent) = current {
        if compound_matches(&parent, &complex[index]) {
            if index == 0 {
                return true;
            }
            index -= 1;
        }
        current = parent_element(&parent);
    }
    false
}

pub fn matches_any(node: &NodeRef, selectors: &[Vec<Compound>]) -> bool {
    selectors.iter().any(|complex| complex_matches(node, complex))
}

pub fn matches(node: &NodeRef, selector: &str) -> bool {
    matches_any(node, &parse_selector(selector))
}

pub fn closest(node: &NodeRef, selector: &str) -> Option<NodeRef> {
    let selectors = parse_selector(selector);
    let mut current = Some(Rc::clone(node));
    while let Some(candidate) = current {
        let is_element = match candidate.try_borrow() {
            Ok(data) => data.node_type == 1,
            Err(_) => false,
        };
        if !is_element {
            break;
        }
        if matches_any(&candidate, &selectors) {
            return Some(candidate);
        }
        current = parent_element(&candidate);
    }
    None
}

pub fn query_selector_all(node: &NodeRef, selector: &str) -> Vec<NodeRef> {
    let selectors = parse_selector(selector);
    let mut out = Vec::new();
    walk(node, &selectors, &mut out);
    out
}

fn walk(node: &NodeRef, selectors: &[Vec<Compound>], out: &mut Vec<NodeRef>) {
    let children = match node.try_borrow() {
        Ok(data) => data.children.clone(),
        Err(_) => return,
    };
    for child in children {
        let is_element = match child.try_borrow() {
            Ok(data) => data.node_type == 1,
            Err(_) => false,
        };
        if !is_element {
            continue;
        }
        if matches_any(&child, selectors) {
            out.push(Rc::clone(&child));
        }
        walk(&child, selectors, out);
    }
}

pub fn query_selector(node: &NodeRef, selector: &str) -> Option<NodeRef> {
    query_selector_all(node, selector).into_iter().next()
}
