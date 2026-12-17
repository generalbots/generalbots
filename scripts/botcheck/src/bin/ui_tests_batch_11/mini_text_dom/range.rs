pub fn split_text(node: &TextRef, offset: usize) -> TextRef {
    let (owner, data) = {
        let borrowed = node.borrow();
        (borrowed.owner.clone(), borrowed.data.clone())
    };
    let head = slice_chars(&data, 0, offset);
    let tail = slice_chars(&data, offset, char_len(&data));
    let tail_ref = Rc::new(RefCell::new(TextData {
        owner,
        parent: None,
        data: tail,
    }));
    node.borrow_mut().data = head;
    let self_node = TNode::Text(Rc::clone(node));
    if let Some(parent) = self_node.parent_node() {
        let next = self_node.next_sibling();
        let tail_node = TNode::Text(Rc::clone(&tail_ref));
        parent.insert_before(&tail_node, next.as_ref());
    }
    tail_ref
}

pub fn delete_data(node: &TextRef, offset: usize, count: usize) {
    let data = node.borrow().data.clone();
    let chars: Vec<char> = data.chars().collect();
    let from = offset.min(chars.len());
    let to = (offset + count).min(chars.len());
    let mut next = String::new();
    next.extend(chars[..from].iter());
    next.extend(chars[to..].iter());
    node.borrow_mut().data = next;
}

pub fn insert_data(node: &TextRef, offset: usize, value: &str) {
    let data = node.borrow().data.clone();
    let chars: Vec<char> = data.chars().collect();
    let at = offset.min(chars.len());
    let mut next = String::new();
    next.extend(chars[..at].iter());
    next.push_str(value);
    next.extend(chars[at..].iter());
    node.borrow_mut().data = next;
}

pub fn text_nodes(root: &TNode) -> Vec<TextRef> {
    if let TNode::Text(data) = root {
        return vec![Rc::clone(data)];
    }
    let mut out = Vec::new();
    walk_text(root, &mut out);
    out
}

fn walk_text(node: &TNode, out: &mut Vec<TextRef>) {
    for child in node.child_nodes() {
        match child {
            TNode::Text(data) => out.push(data),
            TNode::Element(_) => walk_text(&child, out),
            TNode::Fragment(_) => {}
        }
    }
}

pub fn text_of(root: &TNode) -> String {
    text_nodes(root)
        .iter()
        .map(|node| node.borrow().data.clone())
        .collect()
}

pub fn top_ancestor(node: &TNode) -> TNode {
    let mut current = node.clone();
    while let Some(parent) = current.parent_node() {
        current = parent;
    }
    current
}

pub fn global_offset(root: &TNode, node: &TNode, offset: usize) -> usize {
    if node.node_type() == 3 {
        let mut total = 0;
        for text in text_nodes(root) {
            let text_node = TNode::Text(Rc::clone(&text));
            if text_node.ptr_eq(node) {
                return total + offset;
            }
            total += char_len(&text.borrow().data);
        }
        return total;
    }
    let mut total = 0;
    let children = node.child_nodes();
    for child in children.iter().take(offset) {
        if let TNode::Text(data) = child {
            total += char_len(&data.borrow().data);
        } else {
            total += char_len(&text_of(child));
        }
    }
    total
}

pub fn locate(root: &TNode, offset: usize) -> (Option<TextRef>, usize) {
    let nodes = text_nodes(root);
    let mut consumed = 0;
    for node in &nodes {
        let length = char_len(&node.borrow().data);
        if offset <= consumed + length {
            return (Some(Rc::clone(node)), offset - consumed);
        }
        consumed += length;
    }
    let last = nodes.last().cloned();
    let local = last
        .as_ref()
        .map(|node| char_len(&node.borrow().data))
        .unwrap_or(0);
    (last, local)
}

pub struct TreeWalker {
    pub root: TNode,
    pub current_node: Option<TNode>,
    index: isize,
}

impl TreeWalker {
    pub fn new(root: TNode) -> Self {
        Self {
            current_node: Some(root.clone()),
            root,
            index: -1,
        }
    }
    pub fn next_node(&mut self) -> Option<TNode> {
        let nodes = text_nodes(&self.root);
        self.index += 1;
        if self.index < 0 || self.index as usize >= nodes.len() {
            self.current_node = None;
            return None;
        }
        let node = TNode::Text(Rc::clone(&nodes[self.index as usize]));
        self.current_node = Some(node.clone());
        Some(node)
    }
}

pub struct Range {
    pub owner: Option<Document>,
    pub start_container: Option<TNode>,
    pub start_offset: usize,
    pub end_container: Option<TNode>,
    pub end_offset: usize,
    pub root: Option<TNode>,
}

impl Range {
    pub fn new(owner: Document) -> Self {
        Self {
            owner: Some(owner),
            start_container: None,
            start_offset: 0,
            end_container: None,
            end_offset: 0,
            root: None,
        }
    }
    pub fn clone_range(&self) -> Range {
        Range {
            owner: self.owner.clone(),
            start_container: self.start_container.clone(),
            start_offset: self.start_offset,
            end_container: self.end_container.clone(),
            end_offset: self.end_offset,
            root: self.root.clone(),
        }
    }
    pub fn select_node_contents(&mut self, node: &TNode) {
        self.root = Some(node.clone());
        self.start_container = Some(node.clone());
        self.start_offset = 0;
        self.end_container = Some(node.clone());
        self.end_offset = node.child_nodes().len();
    }
    pub fn set_start(&mut self, node: &TNode, offset: usize) {
        self.start_container = Some(node.clone());
        self.start_offset = offset;
    }
    pub fn set_end(&mut self, node: &TNode, offset: usize) {
        self.end_container = Some(node.clone());
        self.end_offset = offset;
    }
    pub fn collapse(&mut self, to_start: bool) {
        if to_start {
            self.end_container = self.start_container.clone();
            self.end_offset = self.start_offset;
        } else {
            self.start_container = self.end_container.clone();
            self.start_offset = self.end_offset;
        }
    }
    pub fn to_string(&self) -> String {
        let fallback;
        let root = match &self.root {
            Some(root) => root,
            None => match &self.start_container {
                Some(node) => {
                    fallback = top_ancestor(node);
                    &fallback
                }
                None => return String::new(),
            },
        };
        let start_node = match &self.start_container {
            Some(node) => node,
            None => return String::new(),
        };
        let end_node = match &self.end_container {
            Some(node) => node,
            None => return String::new(),
        };
        let start = global_offset(root, start_node, self.start_offset);
        let end = global_offset(root, end_node, self.end_offset);
        slice_chars(&text_of(root), start, end)
    }
    pub fn delete_contents(&mut self) {
        let root = match self.root.clone() {
            Some(root) => root,
            None => match self
                .start_container
                .as_ref()
                .map(top_ancestor)
            {
                Some(node) => node,
                None => return,
            },
        };
        let start = self
            .start_container
            .as_ref()
            .map(|node| global_offset(&root, node, self.start_offset))
            .unwrap_or(0);
        let end = self
            .end_container
            .as_ref()
            .map(|node| global_offset(&root, node, self.end_offset))
            .unwrap_or(0);
        let (anchor_node, anchor_local) = locate(&root, start);
        let nodes = text_nodes(&root);
        let mut consumed = 0;
        for node in nodes {
            let length = char_len(&node.borrow().data);
            let node_start = consumed;
            let node_end = consumed + length;
            if node_end > start && node_start < end {
                let from = start.max(node_start) - node_start;
                let to = end.min(node_end) - node_start;
                delete_data(&node, from, to - from);
            }
            consumed = node_end;
        }
        self.root = Some(root);
        if let Some(anchor) = anchor_node {
            let data_len = char_len(&anchor.borrow().data);
            let offset = anchor_local.min(data_len);
            let node = TNode::Text(anchor);
            self.start_container = Some(node.clone());
            self.start_offset = offset;
            self.end_container = Some(node);
            self.end_offset = offset;
        }
    }
    pub fn insert_node(&self, node: &TNode) {
        let start = match &self.start_container {
            Some(start) => start.clone(),
            None => return,
        };
        let children = if node.node_type() == 11 {
            node.child_nodes()
        } else {
            vec![node.clone()]
        };
        if let TNode::Text(text) = &start {
            let parent = match start.parent_node() {
                Some(parent) => parent,
                None => return,
            };
            let tail = split_text(text, self.start_offset);
            let tail_node = TNode::Text(tail);
            for child in children {
                parent.insert_before(&child, Some(&tail_node));
            }
        } else {
            let reference = start.child_nodes().get(self.start_offset).cloned();
            for child in children {
                start.insert_before(&child, reference.as_ref());
            }
        }
    }
}

