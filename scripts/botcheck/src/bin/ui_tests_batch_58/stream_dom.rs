use super::support::regex;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Element,
    Text,
    Comment,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub kind: NodeKind,
    pub tag: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<usize>,
    pub text: String,
    stream_html: Option<String>,
    prefix_count: Option<usize>,
}

pub struct Dom {
    pub nodes: Vec<Node>,
}

pub fn paragraphs(text: &str) -> String {
    let re = regex(r"\n{2,}");
    re.split(text)
        .filter(|part| !part.is_empty())
        .map(|part| format!("<p>{part}</p>"))
        .collect::<Vec<_>>()
        .join("")
}

impl Dom {
    pub fn new() -> Self {
        Self { nodes: Vec::new() }
    }

    fn create(&mut self, kind: NodeKind, tag: &str) -> usize {
        let id = self.nodes.len();
        self.nodes.push(Node {
            kind,
            tag: tag.to_string(),
            attrs: Vec::new(),
            children: Vec::new(),
            text: String::new(),
            stream_html: None,
            prefix_count: None,
        });
        id
    }

    pub fn host(&mut self) -> usize {
        self.create(NodeKind::Element, "div")
    }

    fn parse_fragment(&mut self, html: &str) -> Vec<usize> {
        let mut root = Vec::new();
        let mut stack: Vec<usize> = Vec::new();
        let mut i = 0usize;
        let attr_re = regex(r#"([A-Za-z0-9_-]+)\s*=\s*"([^"]*)""#);
        while i < html.len() {
            if html.as_bytes()[i] == b'<' {
                let Some(rel_end) = html[i..].find('>') else {
                    break;
                };
                let end = i + rel_end;
                let content = &html[i + 1..end];
                if content.starts_with('/') {
                    stack.pop();
                    i = end + 1;
                    continue;
                }
                let trimmed = content.trim();
                let self_closing = trimmed.ends_with('/');
                let name_end = content
                    .find(|ch: char| ch.is_whitespace())
                    .unwrap_or(content.len());
                let tag = content[..name_end].to_ascii_lowercase();
                let attrs_text = if name_end < content.len() {
                    &content[name_end..]
                } else {
                    ""
                };
                let attrs: Vec<(String, String)> = attr_re
                    .captures_iter(attrs_text)
                    .filter_map(|capture| {
                        Some((
                            capture.get(1)?.as_str().to_string(),
                            capture.get(2)?.as_str().to_string(),
                        ))
                    })
                    .collect();
                let id = self.create(NodeKind::Element, &tag);
                self.nodes[id].attrs = attrs;
                if let Some(parent) = stack.last().copied() {
                    self.nodes[parent].children.push(id);
                } else {
                    root.push(id);
                }
                if !self_closing && !matches!(tag.as_str(), "br" | "img" | "input" | "hr") {
                    stack.push(id);
                }
                i = end + 1;
            } else {
                let next = html[i..].find('<').map(|offset| i + offset).unwrap_or(html.len());
                let segment = html[i..next].to_string();
                if !segment.is_empty() {
                    let id = self.create(NodeKind::Text, "#text");
                    self.nodes[id].text = segment;
                    if let Some(parent) = stack.last().copied() {
                        self.nodes[parent].children.push(id);
                    } else {
                        root.push(id);
                    }
                }
                i = next;
            }
        }
        root
    }

    fn outer_html(&self, id: usize) -> String {
        let node = &self.nodes[id];
        match node.kind {
            NodeKind::Text => node.text.clone(),
            NodeKind::Comment => format!("<!--{}-->", node.text),
            NodeKind::Element => {
                let attrs = node
                    .attrs
                    .iter()
                    .map(|(name, value)| format!(" {name}=\"{value}\""))
                    .collect::<String>();
                let inner = node
                    .children
                    .iter()
                    .map(|child| self.outer_html(*child))
                    .collect::<String>();
                format!("<{}{attrs}>{inner}</{}>", node.tag, node.tag)
            }
        }
    }

    pub fn inner_html(&self, id: usize) -> String {
        self.nodes[id]
            .children
            .iter()
            .map(|child| self.outer_html(*child))
            .collect::<String>()
    }

    pub fn text_content(&self, id: usize) -> String {
        let node = &self.nodes[id];
        match node.kind {
            NodeKind::Text | NodeKind::Comment => node.text.clone(),
            NodeKind::Element => node
                .children
                .iter()
                .map(|child| self.text_content(*child))
                .collect::<String>(),
        }
    }

    fn node_name(&self, id: usize) -> String {
        let node = &self.nodes[id];
        match node.kind {
            NodeKind::Text => "#text".to_string(),
            NodeKind::Comment => "#comment".to_string(),
            NodeKind::Element => node.tag.to_ascii_uppercase(),
        }
    }

    fn signature(&self, id: usize) -> String {
        let node = &self.nodes[id];
        match node.kind {
            NodeKind::Text => format!("#text\0{}", node.text),
            NodeKind::Comment => format!("#comment\0{}", node.text),
            NodeKind::Element => {
                let html = node
                    .stream_html
                    .clone()
                    .unwrap_or_else(|| self.outer_html(id));
                format!("{}\0{}", self.node_name(id), html)
            }
        }
    }

    fn mark_stream_html(&mut self, id: usize, html: String) {
        let node = &mut self.nodes[id];
        if node.kind == NodeKind::Element && node.stream_html.is_none() {
            node.stream_html = Some(html);
        }
    }

    fn sync_text(&mut self, current: usize, desired: usize) -> bool {
        if self.nodes[current].kind != NodeKind::Text
            || self.nodes[desired].kind != NodeKind::Text
        {
            return false;
        }
        self.nodes[current].text = self.nodes[desired].text.clone();
        true
    }

    fn open_tag(&self, id: usize) -> String {
        let html = self.outer_html(id);
        match html.find('>') {
            Some(end) => html[..=end].to_string(),
            None => html,
        }
    }

    fn can_recurse(&self, current: usize, desired: usize) -> bool {
        if self.nodes[current].kind != NodeKind::Element
            || self.nodes[desired].kind != NodeKind::Element
        {
            return false;
        }
        let current_name = self.node_name(current);
        if current_name != self.node_name(desired) {
            return false;
        }
        if !matches!(
            current_name.as_str(),
            "UL" | "OL" | "BLOCKQUOTE" | "TABLE" | "THEAD" | "TBODY" | "TR" | "DL"
        ) {
            return false;
        }
        self.open_tag(current) == self.open_tag(desired)
    }

    fn has_class(&self, id: usize, class: &str) -> bool {
        self.nodes[id].attrs.iter().any(|(name, value)| {
            name == "class" && value.split_whitespace().any(|item| item == class)
        })
    }

    fn is_preserved(&self, id: usize) -> bool {
        if self.nodes[id].kind != NodeKind::Element {
            return false;
        }
        ["gb-live-artifact", "message-actions", "gb-artifact-btn", "gb-retry-btn"]
            .iter()
            .any(|class| self.has_class(id, class))
    }

    fn reconcile_nodes(
        &mut self,
        container: usize,
        current: &[usize],
        desired: &[usize],
        anchor: Option<usize>,
    ) {
        let mut common = 0usize;
        while common < current.len() && common < desired.len() {
            let cur = current[common];
            let des = desired[common];
            if self.sync_text(cur, des) {
                common += 1;
                continue;
            }
            if self.signature(cur) == self.signature(des) {
                let html = self.outer_html(des);
                self.mark_stream_html(cur, html);
                common += 1;
                continue;
            }
            if self.can_recurse(cur, des) {
                let cur_children = self.nodes[cur].children.clone();
                let des_children = self.nodes[des].children.clone();
                self.reconcile_nodes(cur, &cur_children, &des_children, None);
                common += 1;
                continue;
            }
            break;
        }
        for id in &current[common..] {
            let position = self.nodes[container]
                .children
                .iter()
                .position(|child| child == id);
            if let Some(position) = position {
                self.nodes[container].children.remove(position);
            }
        }
        for node in &desired[common..] {
            if self.nodes[*node].kind == NodeKind::Element {
                let html = self.outer_html(*node);
                self.nodes[*node].stream_html = Some(html);
            }
            if let Some(anchor) = anchor {
                let position = self.nodes[container]
                    .children
                    .iter()
                    .position(|child| *child == anchor);
                if let Some(position) = position {
                    self.nodes[container].children.insert(position, *node);
                    continue;
                }
            }
            self.nodes[container].children.push(*node);
        }
    }

    fn prefix_length(&self, container: usize, desired_prefix: &[usize]) -> usize {
        if let Some(count) = self.nodes[container].prefix_count {
            return count.min(self.nodes[container].children.len());
        }
        let nodes = self.nodes[container].children.clone();
        let mut structural = 0usize;
        for id in &nodes {
            let node = &self.nodes[*id];
            if node.kind == NodeKind::Text && node.text.trim().is_empty() {
                continue;
            }
            if node.kind == NodeKind::Element
                && (self.has_class(*id, "thinking-section") || self.has_class(*id, "gb-tool-card"))
            {
                structural += 1;
                continue;
            }
            break;
        }
        if structural > 0 {
            return structural;
        }
        let mut matched = 0usize;
        while matched < desired_prefix.len()
            && matched < nodes.len()
            && self.signature(nodes[matched]) == self.signature(desired_prefix[matched])
        {
            matched += 1;
        }
        if matched == desired_prefix.len() {
            matched
        } else {
            0
        }
    }

    fn reconcile_streaming_content(&mut self, container: usize, prefix_html: &str, body_html: &str) {
        let desired_prefix = self.parse_fragment(prefix_html);
        let desired_body = self.parse_fragment(body_html);
        let current = self.nodes[container].children.clone();
        let mut preserved = Vec::new();
        let mut managed = Vec::new();
        for id in current {
            if self.is_preserved(id) {
                preserved.push(id);
            } else {
                managed.push(id);
            }
        }
        let prefix_count = self
            .prefix_length(container, &desired_prefix)
            .min(managed.len());
        let current_prefix = managed[..prefix_count].to_vec();
        let current_body = managed[prefix_count..].to_vec();
        let body_anchor = current_body.first().copied().or_else(|| preserved.first().copied());
        self.reconcile_nodes(container, &current_prefix, &desired_prefix, body_anchor);
        let tail_anchor = preserved.first().copied();
        self.reconcile_nodes(container, &current_body, &desired_body, tail_anchor);
        self.nodes[container].prefix_count = Some(desired_prefix.len());
    }

    pub fn render(&mut self, container: usize, prefix: &str, body: &str) {
        self.reconcile_streaming_content(container, prefix, body);
    }

    pub fn find_all_tag(&self, root: usize, tag: &str) -> Vec<usize> {
        fn walk(dom: &Dom, id: usize, tag: &str, out: &mut Vec<usize>) {
            for child in &dom.nodes[id].children {
                let node = &dom.nodes[*child];
                if node.kind == NodeKind::Element && node.tag.eq_ignore_ascii_case(tag) {
                    out.push(*child);
                }
                walk(dom, *child, tag, out);
            }
        }
        let mut out = Vec::new();
        walk(self, root, tag, &mut out);
        out
    }

    pub fn find_tag(&self, root: usize, tag: &str) -> Option<usize> {
        self.find_all_tag(root, tag).into_iter().next()
    }
}

pub fn once(prefix: &str, body: &str) -> (Dom, usize) {
    let mut dom = Dom::new();
    let host = dom.host();
    dom.render(host, prefix, body);
    (dom, host)
}
