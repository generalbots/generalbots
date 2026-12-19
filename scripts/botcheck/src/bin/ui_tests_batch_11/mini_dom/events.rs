pub fn add_event_listener(node: &NodeRef, event_type: &str, listener: Listener) {
    if let Ok(mut data) = node.try_borrow_mut() {
        data.listeners
            .entry(event_type.to_string())
            .or_default()
            .push(listener);
    }
}

pub fn remove_event_listener(node: &NodeRef, event_type: &str, listener: &Listener) {
    if let Ok(mut data) = node.try_borrow_mut() {
        if let Some(list) = data.listeners.get_mut(event_type) {
            list.retain(|item| !Rc::ptr_eq(item, listener));
        }
    }
}

pub fn dispatch_event(node: &NodeRef, event_type: &str) -> bool {
    let event = Event::new(event_type, Rc::clone(node));
    let mut current = Some(Rc::clone(node));
    while let Some(candidate) = current {
        let listeners = match candidate.try_borrow() {
            Ok(data) => data
                .listeners
                .get(event_type)
                .cloned()
                .unwrap_or_default(),
            Err(_) => Vec::new(),
        };
        for listener in listeners {
            (&*listener)(&event, &candidate);
        }
        if event.stopped.get() {
            break;
        }
        current = parent_node(&candidate);
    }
    !event.default_prevented.get()
}

pub fn click(node: &NodeRef) -> bool {
    dispatch_event(node, "click")
}

pub fn is_inert(node: &NodeRef) -> bool {
    let mut current = Some(Rc::clone(node));
    while let Some(candidate) = current {
        let (is_element, inert) = match candidate.try_borrow() {
            Ok(data) => (data.node_type == 1, data.has_attribute("inert")),
            Err(_) => break,
        };
        if !is_element {
            break;
        }
        if inert {
            return true;
        }
        current = parent_node(&candidate);
    }
    false
}

pub fn focus(node: &NodeRef) -> bool {
    if is_inert(node) {
        return false;
    }
    let cell = match node.try_borrow() {
        Ok(data) => Rc::clone(&data.active_element),
        Err(_) => return false,
    };
    *cell.borrow_mut() = Some(Rc::clone(node));
    dispatch_event(node, "focus");
    true
}

pub fn blur(node: &NodeRef) {
    let cell = match node.try_borrow() {
        Ok(data) => Rc::clone(&data.active_element),
        Err(_) => return,
    };
    let should_clear = cell
        .borrow()
        .as_ref()
        .map(|current| Rc::ptr_eq(current, node))
        .unwrap_or(false);
    if should_clear {
        *cell.borrow_mut() = None;
    }
}

pub fn get_bounding_rect(node: &NodeRef) -> Rect {
    node.try_borrow().map(|data| data.rect).unwrap_or_default()
}

