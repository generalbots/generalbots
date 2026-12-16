pub fn clone_node(node: &NodeRef, deep: bool) -> NodeRef {
    let data = match node.try_borrow() {
        Ok(data) => data,
        Err(_) => return Rc::clone(node),
    };
    let owner = data.owner.as_ref().and_then(|weak| weak.upgrade());
    let mut copy = Node::new_element(owner.as_ref(), &data.tag_name);
    copy.node_type = data.node_type;
    copy.tag_name = data.tag_name.clone();
    copy.node_value = data.node_value.clone();
    copy.attributes = data.attributes.clone();
    copy.class_name = data.class_name.clone();
    copy._text = data._text.clone();
    copy.value = data.value.clone();
    copy.checked = data.checked;
    copy.disabled = data.disabled;
    copy.hidden = data.hidden;
    copy.required = data.required;
    copy.rect = data.rect;
    let children = if deep {
        data.children.clone()
    } else {
        Vec::new()
    };
    drop(data);
    let copy_ref = Rc::new(RefCell::new(copy));
    for child in children {
        let child_copy = clone_node(&child, true);
        append_child(&copy_ref, &child_copy);
    }
    copy_ref
}

pub fn insert_adjacent_element(node: &NodeRef, position: &str, new_node: &NodeRef) -> Option<NodeRef> {
    match position {
        "afterend" => {
            let parent = parent_node(node)?;
            let next = next_sibling(node);
            return Some(insert_before(&parent, new_node, next.as_ref()));
        }
        "beforebegin" => {
            let parent = parent_node(node)?;
            return Some(insert_before(&parent, new_node, Some(node)));
        }
        "afterbegin" => {
            let first = first_child(node);
            return Some(insert_before(node, new_node, first.as_ref()));
        }
        "beforeend" => return Some(append_child(node, new_node)),
        _ => None,
    }
}

pub fn replace_with(node: &NodeRef, replacement: &NodeRef) {
    let parent = match parent_node(node) {
        Some(parent) => parent,
        None => return,
    };
    insert_before(&parent, replacement, Some(node));
    remove_child(&parent, node);
}

pub fn labels(node: &NodeRef) -> Vec<NodeRef> {
    let mut out = Vec::new();
    let mut current = parent_element(node);
    while let Some(parent) = current {
        let is_label = parent
            .try_borrow()
            .map(|data| data.tag_name == "LABEL")
            .unwrap_or(false);
        if is_label {
            out.push(Rc::clone(&parent));
        }
        current = parent_element(&parent);
    }
    let (id, owner) = match node.try_borrow() {
        Ok(data) => (
            data.get_attribute("id"),
            data.owner.as_ref().and_then(|weak| weak.upgrade()),
        ),
        Err(_) => (None, None),
    };
    if let (Some(id), Some(owner)) = (id, owner) {
        if !id.is_empty() {
            let selector = format!("label[for=\"{id}\"]");
            out.extend(selector::query_selector_all(&owner, &selector));
        }
    }
    out
}

pub fn t_bodies(node: &NodeRef) -> Vec<NodeRef> {
    node.try_borrow()
        .map(|data| {
            data.children
                .iter()
                .filter(|child| {
                    child
                        .try_borrow()
                        .map(|item| item.tag_name == "TBODY")
                        .unwrap_or(false)
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

pub fn rows(node: &NodeRef) -> Vec<NodeRef> {
    let (tag, children, bodies) = match node.try_borrow() {
        Ok(data) => (
            data.tag_name.clone(),
            data.children.clone(),
            t_bodies(node),
        ),
        Err(_) => return Vec::new(),
    };
    if tag == "TABLE" {
        let mut out = Vec::new();
        for body in bodies {
            out.extend(rows(&body));
        }
        for child in children {
            if child
                .try_borrow()
                .map(|item| item.tag_name == "TR")
                .unwrap_or(false)
            {
                out.push(child);
            }
        }
        out
    } else {
        children
            .into_iter()
            .filter(|child| {
                child
                    .try_borrow()
                    .map(|item| item.tag_name == "TR")
                    .unwrap_or(false)
            })
            .collect()
    }
}

pub fn cells(node: &NodeRef) -> Vec<NodeRef> {
    node.try_borrow()
        .map(|data| {
            data.children
                .iter()
                .filter(|child| {
                    child
                        .try_borrow()
                        .map(|item| item.tag_name == "TD" || item.tag_name == "TH")
                        .unwrap_or(false)
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

pub fn section_row_index(node: &NodeRef) -> i32 {
    let parent = match parent_node(node) {
        Some(parent) => parent,
        None => return -1,
    };
    let is_body = parent
        .try_borrow()
        .map(|data| data.tag_name == "TBODY")
        .unwrap_or(false);
    if !is_body {
        return -1;
    }
    let list = rows(&parent);
    list.iter()
        .position(|row| Rc::ptr_eq(row, node))
        .map(|index| index as i32)
        .unwrap_or(-1)
}

pub fn cell_index(node: &NodeRef) -> i32 {
    let parent = match parent_node(node) {
        Some(parent) => parent,
        None => return -1,
    };
    let is_row = parent
        .try_borrow()
        .map(|data| data.tag_name == "TR")
        .unwrap_or(false);
    if !is_row {
        return -1;
    }
    let list = cells(&parent);
    list.iter()
        .position(|cell| Rc::ptr_eq(cell, node))
        .map(|index| index as i32)
        .unwrap_or(-1)
}
