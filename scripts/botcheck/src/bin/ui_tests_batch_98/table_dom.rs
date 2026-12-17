//! Lightweight DOM helpers for the docs table port.

use regex::Regex;

#[derive(Clone, Debug)]
pub(super) struct TNode {
    pub(super) tag: String,
    pub(super) attrs: Vec<(String, String)>,
    pub(super) children: Vec<usize>,
    pub(super) parent: Option<usize>,
    pub(super) is_text: bool,
    pub(super) text: String,
    pub(super) raw_html: Option<String>,
}

#[derive(Clone, Debug)]
pub(super) struct TableDom {
    pub(super) nodes: Vec<TNode>,
}

impl TableDom {
    pub(super) fn new() -> Self {
        Self { nodes: Vec::new() }
    }

    pub(super) fn create(&mut self, tag: &str, attrs: &[(&str, &str)]) -> usize {
        let node = TNode {
            tag: tag.to_lowercase(),
            attrs: attrs
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect(),
            children: Vec::new(),
            parent: None,
            is_text: false,
            text: String::new(),
            raw_html: None,
        };
        self.nodes.push(node);
        self.nodes.len() - 1
    }

    pub(super) fn create_text(&mut self, text: &str) -> usize {
        let node = TNode {
            tag: "#text".to_string(),
            attrs: Vec::new(),
            children: Vec::new(),
            parent: None,
            is_text: true,
            text: text.to_string(),
            raw_html: None,
        };
        self.nodes.push(node);
        self.nodes.len() - 1
    }

    pub(super) fn detach(&mut self, child: usize) {
        let parent = match self.nodes[child].parent {
            Some(value) => value,
            None => return,
        };
        self.nodes[parent].children.retain(|node| *node != child);
        self.nodes[child].parent = None;
    }

    pub(super) fn append(&mut self, parent: usize, child: usize) {
        self.detach(child);
        self.nodes[child].parent = Some(parent);
        self.nodes[parent].children.push(child);
    }

    pub(super) fn insert_before(&mut self, parent: usize, child: usize, reference: Option<usize>) {
        self.detach(child);
        self.nodes[child].parent = Some(parent);
        match reference {
            Some(ref_node) => {
                let index = self.nodes[parent]
                    .children
                    .iter()
                    .position(|node| *node == ref_node);
                match index {
                    Some(pos) => self.nodes[parent].children.insert(pos, child),
                    None => self.nodes[parent].children.push(child),
                }
            }
            None => self.nodes[parent].children.push(child),
        }
    }

    pub(super) fn replace_child(&mut self, parent: usize, old: usize, fresh: usize) {
        self.detach(fresh);
        let index = self.nodes[parent].children.iter().position(|node| *node == old);
        match index {
            Some(pos) => {
                self.nodes[parent].children[pos] = fresh;
                self.nodes[fresh].parent = Some(parent);
                self.nodes[old].parent = None;
            }
            None => self.append(parent, fresh),
        }
    }

    pub(super) fn get_attr(&self, node: usize, name: &str) -> Option<String> {
        self.nodes[node]
            .attrs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone())
    }

    pub(super) fn attr(&self, node: usize, name: &str) -> String {
        match self.get_attr(node, name) {
            Some(value) => value,
            None => String::new(),
        }
    }

    pub(super) fn set_attr(&mut self, node: usize, name: &str, value: &str) {
        for pair in &mut self.nodes[node].attrs {
            if pair.0 == name {
                pair.1 = value.to_string();
                return;
            }
        }
        self.nodes[node].attrs.push((name.to_string(), value.to_string()));
    }

    pub(super) fn remove_attr(&mut self, node: usize, name: &str) {
        self.nodes[node].attrs.retain(|(key, _)| key != name);
    }

    pub(super) fn set_inner_html(&mut self, node: usize, html: &str) {
        self.nodes[node].children.clear();
        self.nodes[node].raw_html = Some(html.to_string());
    }

    pub(super) fn inner_html(&self, node: usize) -> String {
        match &self.nodes[node].raw_html {
            Some(raw) if self.nodes[node].children.is_empty() => raw.clone(),
            _ => {
                let mut out = String::new();
                for child in &self.nodes[node].children {
                    out.push_str(&self.serialize(*child));
                }
                out
            }
        }
    }

    pub(super) fn attr_list(&self, node: usize, skip: &[&str]) -> Vec<(String, String)> {
        self.nodes[node]
            .attrs
            .iter()
            .filter(|(name, _)| !skip.contains(&name.as_str()))
            .cloned()
            .collect()
    }

    pub(super) fn apply_attrs(&mut self, node: usize, attrs: &[(String, String)]) {
        for (name, value) in attrs {
            self.set_attr(node, name, value);
        }
    }

    pub(super) fn serialize(&self, node: usize) -> String {
        if self.nodes[node].is_text {
            return self.nodes[node].text.clone();
        }
        let tag = self.nodes[node].tag.clone();
        let mut attrs = String::new();
        for (name, value) in &self.nodes[node].attrs {
            attrs.push_str(&format!(" {name}=\"{value}\""));
        }
        let inner = match &self.nodes[node].raw_html {
            Some(raw) if self.nodes[node].children.is_empty() => raw.clone(),
            _ => {
                let mut out = String::new();
                for child in &self.nodes[node].children {
                    out.push_str(&self.serialize(*child));
                }
                out
            }
        };
        format!("<{tag}{attrs}>{inner}</{tag}>")
    }

    pub(super) fn text_content(&self, node: usize) -> String {
        if self.nodes[node].is_text {
            return self.nodes[node].text.clone();
        }
        if self.nodes[node].children.is_empty() {
            return match &self.nodes[node].raw_html {
                Some(raw) => raw.clone(),
                None => String::new(),
            };
        }
        let mut out = String::new();
        for child in &self.nodes[node].children {
            out.push_str(&self.text_content(*child));
        }
        out
    }

    pub(super) fn contains(&self, ancestor: usize, node: usize) -> bool {
        let mut cursor = Some(node);
        while let Some(current) = cursor {
            if current == ancestor {
                return true;
            }
            cursor = self.nodes[current].parent;
        }
        false
    }

    pub(super) fn closest_tag(&self, node: usize, tags: &[&str]) -> Option<usize> {
        let mut cursor = Some(node);
        while let Some(current) = cursor {
            if !self.nodes[current].is_text && tags.contains(&self.nodes[current].tag.as_str()) {
                return Some(current);
            }
            cursor = self.nodes[current].parent;
        }
        None
    }

    pub(super) fn own_cell(&self, node: usize) -> Option<usize> {
        self.closest_tag(node, &["td", "th"])
    }

    pub(super) fn own_cells(&self, table: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut stack = vec![table];
        while let Some(current) = stack.pop() {
            if current != table && !self.nodes[current].is_text {
                let tag = self.nodes[current].tag.as_str();
                if (tag == "td" || tag == "th")
                    && self.closest_tag(current, &["table"]) == Some(table)
                {
                    out.push(current);
                }
            }
            for child in self.nodes[current].children.iter().rev() {
                if !self.nodes[*child].is_text {
                    stack.push(*child);
                }
            }
        }
        out
    }

    pub(super) fn query_attr(&self, root: usize, attr: &str, value: &str) -> Option<usize> {
        let children = self.nodes[root].children.clone();
        for child in children {
            if self.get_attr(child, attr).as_deref() == Some(value) {
                return Some(child);
            }
            if let Some(found) = self.query_attr(child, attr, value) {
                return Some(found);
            }
        }
        None
    }
}

pub(super) fn first_token(text: &str) -> String {
    match text.split_whitespace().next() {
        Some(value) => value.to_string(),
        None => String::new(),
    }
}

pub(super) fn parse_attrs(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let rx = match Regex::new(r#"([^\s=/>]+)="([^"]*)""#) {
        Ok(rx) => rx,
        Err(_) => return out,
    };
    for cap in rx.captures_iter(text) {
        let name = match cap.get(1) {
            Some(value) => value.as_str().to_string(),
            None => continue,
        };
        let val = match cap.get(2) {
            Some(value) => value.as_str().to_string(),
            None => String::new(),
        };
        out.push((name, val));
    }
    out
}

fn opening_tag(text: &str, start: usize) -> Option<(usize, usize)> {
    let head = &text[start..];
    let lt = head.find('<')? + start;
    let gt = text[lt..].find('>')? + lt;
    Some((lt, gt))
}

pub(super) fn parse_table_html(dom: &mut TableDom, html: &str) -> Option<usize> {
    let text = html.trim();
    if !text.starts_with("<table") {
        return None;
    }
    let open_end = text.find('>')?;
    let open = &text[..=open_end];
    let close_start = text.rfind("</table>")?;
    if close_start < open_end {
        return None;
    }
    let attrs = parse_attrs(&open[..]);
    let pair_refs: Vec<(&str, &str)> = attrs
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    let table = dom.create("table", &pair_refs);
    let body = &text[open_end + 1..close_start];
    let mut cursor = 0;
    while let Some((lt, gt)) = opening_tag(body, cursor) {
        if body[lt..].starts_with("</") {
            cursor = gt + 1;
            continue;
        }
        let tag = first_token(&body[lt + 1..gt]).to_lowercase();
        if !["thead", "tbody", "tfoot"].contains(&tag.as_str()) {
            cursor = gt + 1;
            continue;
        }
        let close_tag = format!("</{tag}>");
        let section_end = match body[gt + 1..].find(&close_tag) {
            Some(pos) => gt + 1 + pos,
            None => body.len(),
        };
        let section_attrs = parse_attrs(&body[lt..=gt]);
        let pair_refs: Vec<(&str, &str)> = section_attrs
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        let section = dom.create(&tag, &pair_refs);
        let inner = &body[gt + 1..section_end];
        let mut row_cursor = 0;
        while let Some((rlt, rgt)) = opening_tag(inner, row_cursor) {
            if inner[rlt..].starts_with("</tr") {
                row_cursor = rgt + 1;
                continue;
            }
            let row_close = match inner[rgt + 1..].find("</tr>") {
                Some(pos) => rgt + 1 + pos,
                None => inner.len(),
            };
            if first_token(&inner[rlt + 1..rgt]).to_lowercase() != "tr" {
                row_cursor = rgt + 1;
                continue;
            }
            let row_attrs = parse_attrs(&inner[rlt..=rgt]);
            let refs: Vec<(&str, &str)> = row_attrs.iter().map(|(n, v)| (n.as_str(), v.as_str())).collect();
            let row = dom.create("tr", &refs);
            let row_inner = &inner[rgt + 1..row_close];
            let mut cell_cursor = 0;
            while let Some((clt, cgt)) = opening_tag(row_inner, cell_cursor) {
                if row_inner[clt..].starts_with("</") {
                    cell_cursor = cgt + 1;
                    continue;
                }
                let cell_tag = first_token(&row_inner[clt + 1..cgt]).to_lowercase();
                if cell_tag != "td" && cell_tag != "th" {
                    cell_cursor = cgt + 1;
                    continue;
                }
                let close = format!("</{cell_tag}>");
                let cell_end = match row_inner[cgt + 1..].find(&close) {
                    Some(pos) => cgt + 1 + pos,
                    None => row_inner.len(),
                };
                let cell_attrs = parse_attrs(&row_inner[clt..=cgt]);
                let refs: Vec<(&str, &str)> = cell_attrs.iter().map(|(n, v)| (n.as_str(), v.as_str())).collect();
                let cell = dom.create(&cell_tag, &refs);
                dom.set_inner_html(cell, &row_inner[cgt + 1..cell_end]);
                dom.append(row, cell);
                cell_cursor = cell_end + close.len();
            }
            dom.append(section, row);
            row_cursor = row_close + 5;
        }
        dom.append(table, section);
        cursor = section_end + close_tag.len();
    }
    Some(table)
}

#[derive(Clone, Debug)]
