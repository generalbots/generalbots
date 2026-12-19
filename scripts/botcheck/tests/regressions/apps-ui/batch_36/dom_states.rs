use std::collections::BTreeMap;

/// Minimal DOM node used to port the shared `js/gb-states.js` contract.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Node {
    pub tag: String,
    pub attrs: BTreeMap<String, String>,
    pub classes: Vec<String>,
    pub text: String,
    pub children: Vec<Node>,
}

impl Node {
    pub fn new(tag: &str) -> Self {
        Self {
            tag: tag.to_string(),
            ..Self::default()
        }
    }

    pub fn with_class(tag: &str, class: &str) -> Self {
        let mut node = Self::new(tag);
        node.add_class(class);
        node
    }

    pub fn add_class(&mut self, class: &str) {
        if !self.classes.iter().any(|item| item == class) {
            self.classes.push(class.to_string());
        }
    }

    pub fn has_class(&self, class: &str) -> bool {
        self.classes.iter().any(|item| item == class)
    }

    pub fn set_attr(&mut self, name: &str, value: &str) -> &mut Self {
        self.attrs.insert(name.to_string(), value.to_string());
        self
    }

    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.get(name).map(String::as_str)
    }

    pub fn remove_attr(&mut self, name: &str) {
        self.attrs.remove(name);
    }

    pub fn push(&mut self, child: Node) -> &mut Self {
        self.children.push(child);
        self
    }

    pub fn tag_is(&self, tag: &str) -> bool {
        self.tag.eq_ignore_ascii_case(tag)
    }

    fn collect<'a>(&'a self, out: &mut Vec<&'a Node>) {
        for child in &self.children {
            out.push(child);
            child.collect(out);
        }
    }

    pub fn descendants(&self) -> Vec<&Node> {
        let mut out = Vec::new();
        self.collect(&mut out);
        out
    }

    pub fn find_all_class(&self, class: &str) -> Vec<&Node> {
        self.descendants()
            .into_iter()
            .filter(|node| node.has_class(class))
            .collect()
    }

    pub fn find_class(&self, class: &str) -> Option<&Node> {
        self.find_all_class(class).into_iter().next()
    }

    pub fn find_class_mut(&mut self, class: &str) -> Option<&mut Node> {
        for child in &mut self.children {
            if child.has_class(class) {
                return Some(child);
            }
            if let Some(found) = child.find_class_mut(class) {
                return Some(found);
            }
        }
        None
    }

    pub fn find_all_attr(&self, name: &str) -> Vec<&Node> {
        self.descendants()
            .into_iter()
            .filter(|node| node.attrs.contains_key(name))
            .collect()
    }

    pub fn find_attr(&self, name: &str) -> Option<&Node> {
        self.find_all_attr(name).into_iter().next()
    }

    pub fn find_tag(&self, tag: &str) -> Vec<&Node> {
        self.descendants()
            .into_iter()
            .filter(|node| node.tag_is(tag))
            .collect()
    }
}

#[derive(Clone, Debug, Default)]
pub struct Spec {
    pub title: Option<String>,
    pub desc: Option<String>,
    pub action: Option<String>,
    pub retry: bool,
}

impl Spec {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn title(mut self, title: &str) -> Self {
        self.title = Some(title.to_string());
        self
    }

    pub fn desc(mut self, desc: &str) -> Self {
        self.desc = Some(desc.to_string());
        self
    }

    pub fn retry(mut self) -> Self {
        self.retry = true;
        self
    }
}

pub fn clear(host: &mut Node) {
    host.children.clear();
    host.text.clear();
    host.remove_attr("aria-busy");
}

fn mount(host: &mut Node, node: Node) {
    if host.tag_is("tbody") || host.tag_is("thead") {
        let mut row = Node::new("tr");
        row.set_attr("data-gb-states-cell", "1");
        let mut cell = Node::new("td");
        cell.set_attr("data-gb-states-cell", "1");
        cell.set_attr(
            "colspan",
            host.attr("data-gb-colspan").unwrap_or("8"),
        );
        cell.push(node);
        row.push(cell);
        host.children.clear();
        host.children.push(row);
    } else if host.tag_is("tr") {
        let mut cell = Node::new("td");
        cell.set_attr("data-gb-states-cell", "1");
        cell.set_attr("colspan", host.attr("data-gb-colspan").unwrap_or("8"));
        cell.push(node);
        host.children.clear();
        host.children.push(cell);
    } else {
        host.children.clear();
        host.children.push(node);
    }
}

pub fn skeleton(host: &mut Node, shape: &str) {
    let (rows, lines, card) = match shape {
        "table" => (5, 1, false),
        "cards" => (3, 2, true),
        "detail" => (5, 3, false),
        "single" => (1, 3, false),
        _ => (4, 2, false),
    };
    clear(host);
    let mut wrap = Node::new("div");
    wrap.add_class("gb-states-loading");
    wrap.set_attr("data-gb-states-block", "loading");
    wrap.set_attr("aria-busy", "true");
    wrap.set_attr("role", "status");
    wrap.set_attr("aria-live", "polite");
    let mut label = Node::with_class("span", "sr-only");
    label.text = "Loading…".to_string();
    wrap.push(label);
    for _ in 0..rows {
        if card {
            let mut row = Node::new("div");
            row.add_class("skeleton");
            row.add_class("skeleton-card");
            row.set_attr("aria-hidden", "true");
            wrap.push(row);
        } else {
            let mut row = Node::new("div");
            row.add_class("gb-states-skeleton-row");
            for _ in 0..lines {
                let mut line = Node::new("div");
                line.add_class("skeleton");
                line.add_class("skeleton-text");
                row.push(line);
            }
            row.set_attr("aria-hidden", "true");
            wrap.push(row);
        }
    }
    mount(host, wrap);
    host.set_attr("aria-busy", "true");
}

fn panel(host: &mut Node, kind: &str, spec: &Spec) {
    clear(host);
    let mut wrap = Node::new("div");
    wrap.add_class("empty-state");
    wrap.add_class("gb-empty");
    wrap.add_class(&format!("gb-states-{kind}"));
    wrap.set_attr("data-gb-states-block", kind);
    if kind == "error" {
        wrap.set_attr("role", "alert");
        wrap.set_attr("aria-live", "assertive");
    } else {
        wrap.set_attr("role", "status");
        wrap.set_attr("aria-live", "polite");
    }

    let title = spec.title.clone().unwrap_or_else(|| match kind {
        "filtered" => "No matching results".to_string(),
        "error" => "Something went wrong".to_string(),
        _ => "Nothing here yet".to_string(),
    });
    let mut title_node = Node::with_class("p", "empty-state-title");
    title_node.text = title;
    wrap.push(title_node);

    let desc = spec.desc.clone().unwrap_or_else(|| match kind {
        "filtered" => "No results match the current filters.".to_string(),
        "error" => "This content could not be loaded. Try again.".to_string(),
        _ => "There is nothing to show here yet.".to_string(),
    });
    let mut desc_node = Node::with_class("p", "empty-state-message");
    desc_node.text = desc;
    wrap.push(desc_node);

    if kind == "error" {
        if spec.retry {
            let mut button = Node::with_class("button", "empty-state-action");
            button.set_attr("type", "button");
            button.text = "Try again".to_string();
            wrap.push(button);
        }
    } else {
        let action = spec
            .action
            .clone()
            .or_else(|| (kind == "filtered").then(|| "Clear filters".to_string()));
        if let Some(label) = action {
            let mut button = Node::with_class("button", "empty-state-action");
            button.set_attr("type", "button");
            button.text = label;
            wrap.push(button);
        }
    }
    mount(host, wrap);
    host.remove_attr("aria-busy");
}

pub fn loading(host: &mut Node, shape: &str) {
    skeleton(host, shape);
}

pub fn empty(host: &mut Node, spec: &Spec) {
    panel(host, "empty", spec);
}

pub fn filtered(host: &mut Node, spec: &Spec) {
    panel(host, "filtered", spec);
}

pub fn denied(host: &mut Node, spec: &Spec) {
    let mut options = spec.clone();
    options.retry = true;
    panel(host, "error", &options);
}

pub fn blocks(host: &Node) -> Vec<&Node> {
    host.find_all_attr("data-gb-states-block")
}

pub fn single_block(host: &Node) -> &Node {
    let list = blocks(host);
    assert_eq!(list.len(), 1, "expected exactly one shared state block");
    list[0]
}

pub fn title_of(host: &Node) -> String {
    let block = single_block(host);
    let Some(title) = block.find_class("empty-state-title") else {
        assert!(false, "shared state block has no .empty-state-title");
        return String::new();
    };
    title.text.trim().to_string()
}

pub fn expect_loading(host: &Node) {
    let block = single_block(host);
    assert_eq!(block.attr("data-gb-states-block"), Some("loading"));
    assert_eq!(block.attr("role"), Some("status"));
    assert_eq!(block.attr("aria-live"), Some("polite"));
    assert_eq!(host.attr("aria-busy"), Some("true"));
    assert!(
        block.find_all_class("skeleton").len() > 0,
        "loading block has no skeleton"
    );
}

pub fn expect_empty(host: &Node, expected_title: &str) {
    let block = single_block(host);
    assert_eq!(block.attr("data-gb-states-block"), Some("empty"));
    assert_eq!(block.attr("role"), Some("status"));
    assert_eq!(host.attr("aria-busy"), None);
    assert_eq!(title_of(host), expected_title);
    assert!(
        block.find_class("empty-state-action").is_none(),
        "empty state unexpectedly offers an action"
    );
}

pub fn expect_filtered(host: &Node, expected_title: &str) -> String {
    let block = single_block(host);
    assert_eq!(block.attr("data-gb-states-block"), Some("filtered"));
    assert_eq!(block.attr("role"), Some("status"));
    assert_eq!(block.attr("aria-live"), Some("polite"));
    assert_eq!(host.attr("aria-busy"), None);
    assert_eq!(title_of(host), expected_title);
    let Some(action) = block.find_class("empty-state-action") else {
        assert!(false, "filtered block offers no way out of the filter");
        return String::new();
    };
    assert_eq!(action.text.trim(), "Clear filters");
    action.text.trim().to_string()
}

pub fn expect_denied(host: &Node, expected_title: &str) -> String {
    let block = single_block(host);
    assert_eq!(block.attr("data-gb-states-block"), Some("error"));
    assert_eq!(block.attr("role"), Some("alert"));
    assert_eq!(block.attr("aria-live"), Some("assertive"));
    assert_eq!(host.attr("aria-busy"), None);
    assert_eq!(title_of(host), expected_title);
    let Some(retry) = block.find_class("empty-state-action") else {
        assert!(false, "denied block has no retry control");
        return String::new();
    };
    assert_eq!(retry.text.trim(), "Try again");
    retry.text.trim().to_string()
}
