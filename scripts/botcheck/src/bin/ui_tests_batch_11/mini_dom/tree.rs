pub fn parent_node(node: &NodeRef) -> Option<NodeRef> {
    let parent = match node.try_borrow() {
        Ok(data) => data.parent.clone(),
        Err(_) => None,
    };
    parent.and_then(|weak| weak.upgrade())
}

pub fn parent_element(node: &NodeRef) -> Option<NodeRef> {
    let parent = parent_node(node)?;
    let is_element = match parent.try_borrow() {
        Ok(data) => data.node_type == 1,
        Err(_) => false,
    };
    if is_element {
        Some(parent)
    } else {
        None
    }
}

pub fn append_child(parent: &NodeRef, child: &NodeRef) -> NodeRef {
    if let Some(old_parent) = parent_node(child) {
        remove_child(&old_parent, child);
    }
    {
        let mut data = match child.try_borrow_mut() {
            Ok(data) => data,
            Err(_) => return Rc::clone(child),
        };
        data.parent = Some(Rc::downgrade(parent));
    }
    if let Ok(mut data) = parent.try_borrow_mut() {
        data.children.push(Rc::clone(child));
        data._text = None;
    }
    Rc::clone(child)
}

pub fn remove_child(parent: &NodeRef, child: &NodeRef) -> NodeRef {
    if let Ok(mut data) = parent.try_borrow_mut() {
        data.children.retain(|item| !Rc::ptr_eq(item, child));
        data._text = None;
    }
    if let Ok(mut data) = child.try_borrow_mut() {
        data.parent = None;
    }
    Rc::clone(child)
}

pub fn insert_before(parent: &NodeRef, child: &NodeRef, reference: Option<&NodeRef>) -> NodeRef {
    if let Some(old_parent) = parent_node(child) {
        if !Rc::ptr_eq(&old_parent, parent) {
            remove_child(&old_parent, child);
        } else if let Ok(mut data) = old_parent.try_borrow_mut() {
            data.children.retain(|item| !Rc::ptr_eq(item, child));
        }
    }
    {
        let mut data = match child.try_borrow_mut() {
            Ok(data) => data,
            Err(_) => return Rc::clone(child),
        };
        data.parent = Some(Rc::downgrade(parent));
    }
    if let Ok(mut data) = parent.try_borrow_mut() {
        let index = reference.and_then(|target| {
            data.children
                .iter()
                .position(|item| Rc::ptr_eq(item, target))
        });
        match index {
            Some(index) => data.children.insert(index, Rc::clone(child)),
            None => data.children.push(Rc::clone(child)),
        }
        data._text = None;
    }
    Rc::clone(child)
}

pub fn replace_children(parent: &NodeRef, nodes: &[NodeRef]) {
    if let Ok(mut data) = parent.try_borrow_mut() {
        for child in &data.children {
            if let Ok(mut child_data) = child.try_borrow_mut() {
                child_data.parent = None;
            }
        }
        data.children.clear();
        data._text = None;
        data._inner_html = None;
    }
    for node in nodes {
        append_child(parent, node);
    }
}

pub fn remove(node: &NodeRef) {
    if let Some(parent) = parent_node(node) {
        remove_child(&parent, node);
    }
}

pub fn contains(ancestor: &NodeRef, node: &NodeRef) -> bool {
    let mut current = Some(Rc::clone(node));
    while let Some(candidate) = current {
        if Rc::ptr_eq(&candidate, ancestor) {
            return true;
        }
        current = parent_node(&candidate);
    }
    false
}

pub fn is_connected(node: &NodeRef) -> bool {
    let owner = match node.try_borrow() {
        Ok(data) => data.owner.as_ref().and_then(|weak| weak.upgrade()),
        Err(_) => None,
    };
    let mut current = Rc::clone(node);
    loop {
        let parent = parent_node(&current);
        match parent {
            Some(next) => current = next,
            None => break,
        }
    }
    if let Ok(data) = current.try_borrow() {
        if data.node_type == 9 {
            return true;
        }
    }
    if let Some(owner) = owner {
        if Rc::ptr_eq(&current, &owner) {
            return true;
        }
    }
    false
}

pub fn next_sibling(node: &NodeRef) -> Option<NodeRef> {
    let parent = parent_node(node)?;
    let data = parent.try_borrow().ok()?;
    let index = data
        .children
        .iter()
        .position(|item| Rc::ptr_eq(item, node))?;
    data.children.get(index + 1).cloned()
}

pub fn next_element_sibling(node: &NodeRef) -> Option<NodeRef> {
    let parent = parent_node(node)?;
    let data = parent.try_borrow().ok()?;
    let index = data
        .children
        .iter()
        .position(|item| Rc::ptr_eq(item, node))?;
    for child in data.children.iter().skip(index + 1) {
        if child.try_borrow().map(|item| item.node_type == 1).unwrap_or(false) {
            return Some(Rc::clone(child));
        }
    }
    None
}

pub fn first_child(node: &NodeRef) -> Option<NodeRef> {
    node.try_borrow().ok()?.children.first().cloned()
}
pub fn last_child(node: &NodeRef) -> Option<NodeRef> {
    node.try_borrow().ok()?.children.last().cloned()
}

pub fn text_content(node: &NodeRef) -> String {
    let data = match node.try_borrow() {
        Ok(data) => data,
        Err(_) => return String::new(),
    };
    if data.node_type == 3 {
        return data.node_value.clone();
    }
    if let Some(text) = &data._text {
        return text.clone();
    }
    let children = data.children.clone();
    drop(data);
    let mut out = String::new();
    for child in children {
        out.push_str(&text_content(&child));
    }
    out
}

pub fn set_text_content(node: &NodeRef, value: &str) {
    let owner = match node.try_borrow() {
        Ok(data) => data.owner.as_ref().and_then(|weak| weak.upgrade()),
        Err(_) => None,
    };
    if let Ok(mut data) = node.try_borrow_mut() {
        for child in &data.children {
            if let Ok(mut child_data) = child.try_borrow_mut() {
                child_data.parent = None;
            }
        }
        data.children.clear();
        data._text = None;
    }
    if value.is_empty() {
        if let Ok(mut data) = node.try_borrow_mut() {
            data._text = Some(String::new());
        }
        return;
    }
    let text = match owner {
        Some(doc) => new_text(&doc, value),
        None => new_orphan_text(value),
    };
    append_child(node, &text);
    if let Ok(mut data) = node.try_borrow_mut() {
        data._text = None;
    }
}

pub fn inner_html(node: &NodeRef) -> String {
    let (cached, children) = match node.try_borrow() {
        Ok(data) => (data._inner_html.clone(), data.children.clone()),
        Err(_) => return String::new(),
    };
    if let Some(html) = cached {
        if children.is_empty() {
            return html;
        }
    }
    let mut out = String::new();
    for child in children {
        out.push_str(&serialize(&child));
    }
    out
}

pub fn set_inner_html(node: &NodeRef, value: &str) {
    if let Ok(mut data) = node.try_borrow_mut() {
        data._inner_html = Some(value.to_string());
        for child in &data.children {
            if let Ok(mut child_data) = child.try_borrow_mut() {
                child_data.parent = None;
            }
        }
        data.children.clear();
        data._text = None;
    }
    if !value.is_empty() {
        parse_into(node, value);
        let has_children = node
            .try_borrow()
            .map(|data| !data.children.is_empty())
            .unwrap_or(false);
        if has_children {
            if let Ok(mut data) = node.try_borrow_mut() {
                data._inner_html = None;
            }
        }
    }
}

pub fn set_dataset(node: &NodeRef, key: &str, value: &str) {
    let attr = dataset_attr(key);
    if let Ok(mut data) = node.try_borrow_mut() {
        data.set_attribute(&attr, value);
    }
}
pub fn get_dataset(node: &NodeRef, key: &str) -> Option<String> {
    node.try_borrow().ok()?.get_attribute(&dataset_attr(key))
}
pub fn has_dataset(node: &NodeRef, key: &str) -> bool {
    node.try_borrow()
        .map(|data| data.has_attribute(&dataset_attr(key)))
        .unwrap_or(false)
}
pub fn remove_dataset(node: &NodeRef, key: &str) {
    let attr = dataset_attr(key);
    if let Ok(mut data) = node.try_borrow_mut() {
        data.remove_attribute(&attr);
    }
}

fn dataset_attr(key: &str) -> String {
    let mut out = String::from("data-");
    for ch in key.chars() {
        if ch.is_ascii_uppercase() {
            out.push('-');
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

pub fn class_add(node: &NodeRef, names: &[&str]) {
    if let Ok(mut data) = node.try_borrow_mut() {
        let mut current = data.class_name.clone();
        let mut list: Vec<String> = current
            .split_whitespace()
            .filter(|item| !item.is_empty())
            .map(str::to_string)
            .collect();
        for name in names {
            if !list.iter().any(|item| item == name) {
                list.push((*name).to_string());
            }
        }
        current = list.join(" ");
        data.class_name = current;
    }
}

pub fn class_remove(node: &NodeRef, names: &[&str]) {
    if let Ok(mut data) = node.try_borrow_mut() {
        let list: Vec<String> = data
            .class_name
            .split_whitespace()
            .filter(|item| !item.is_empty() && !names.contains(item))
            .map(str::to_string)
            .collect();
        data.class_name = list.join(" ");
    }
}

pub fn class_contains(node: &NodeRef, name: &str) -> bool {
    node.try_borrow()
        .map(|data| data.class_list().iter().any(|item| item == name))
        .unwrap_or(false)
}

pub fn class_toggle(node: &NodeRef, name: &str, force: Option<bool>) -> bool {
    let contains = class_contains(node, name);
    let on = force.unwrap_or(!contains);
    if on {
        class_add(node, &[name]);
    } else {
        class_remove(node, &[name]);
    }
    on
}

