//! Minimal DOM fixture and selector-cascade helper for batch 49.

use super::css::{media_matches, parse_declarations, split_top_level, Rule};
use regex::Regex;
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct Element {
    pub tag: String,
    pub id: String,
    pub classes: Vec<String>,
    pub attrs: BTreeMap<String, String>,
    pub parent: Option<usize>,
}

#[derive(Default, Clone, Debug)]
pub struct Dom {
    pub nodes: Vec<Element>,
}

impl Dom {
    pub fn new() -> Self {
        Self { nodes: Vec::new() }
    }

    pub fn add(
        &mut self,
        tag: &str,
        id: &str,
        classes: &[&str],
        parent: Option<usize>,
        attrs: &[(&str, &str)],
    ) -> usize {
        let mut attr_map = BTreeMap::new();
        for (name, value) in attrs {
            attr_map.insert((*name).to_string(), (*value).to_string());
        }
        self.nodes.push(Element {
            tag: tag.to_string(),
            id: id.to_string(),
            classes: classes.iter().map(|value| (*value).to_string()).collect(),
            attrs: attr_map,
            parent,
        });
        self.nodes.len() - 1
    }

    pub fn set_class(&mut self, node: usize, class: &str, enabled: bool) {
        if let Some(item) = self.nodes.get_mut(node) {
            let exists = item.classes.iter().any(|name| name == class);
            if enabled && !exists {
                item.classes.push(class.to_string());
            } else if !enabled && exists {
                item.classes.retain(|name| name != class);
            }
        }
    }

    pub fn attr(&self, node: usize, name: &str) -> Option<&str> {
        self.nodes
            .get(node)
            .and_then(|item| item.attrs.get(name))
            .map(String::as_str)
    }

    fn matches_compound(&self, node: usize, compound: &str) -> bool {
        let item = match self.nodes.get(node) {
            Some(value) => value,
            None => return false,
        };
        if compound.contains(':') || compound.contains('[') {
            return false;
        }
        let chars: Vec<char> = compound.chars().collect();
        let mut index = 0usize;
        let mut tag = String::new();
        while index < chars.len() && (chars[index].is_ascii_alphanumeric() || chars[index] == '-') {
            tag.push(chars[index]);
            index += 1;
        }
        if tag == "*" {
            tag.clear();
        }
        if !tag.is_empty() && tag != item.tag {
            return false;
        }
        while index < chars.len() {
            let marker = chars[index];
            index += 1;
            let mut name = String::new();
            while index < chars.len()
                && (chars[index].is_ascii_alphanumeric()
                    || chars[index] == '-'
                    || chars[index] == '_')
            {
                name.push(chars[index]);
                index += 1;
            }
            match marker {
                '#' => {
                    if item.id != name {
                        return false;
                    }
                }
                '.' => {
                    if !item.classes.iter().any(|class| class == &name) {
                        return false;
                    }
                }
                _ => return false,
            }
        }
        true
    }

    pub fn matches(&self, node: usize, selector: &str) -> bool {
        for alternative in split_top_level(selector, ',') {
            if self.matches_selector(node, alternative.trim()) {
                return true;
            }
        }
        false
    }

    fn matches_selector(&self, node: usize, selector: &str) -> bool {
        if selector.is_empty() || selector.contains(':') {
            return false;
        }
        let tokens = selector_tokens(selector);
        if tokens.is_empty() {
            return false;
        }
        let mut compounds: Vec<(Option<char>, String)> = Vec::new();
        let mut pending: Option<char> = None;
        for token in tokens {
            if token == ">" {
                pending = Some('>');
                continue;
            }
            let combinator = pending.take().or_else(|| {
                if compounds.is_empty() {
                    None
                } else {
                    Some(' ')
                }
            });
            compounds.push((combinator, token));
        }
        if compounds.is_empty() {
            return false;
        }
        let last = compounds.len() - 1;
        if !self.matches_compound(node, &compounds[last].1) {
            return false;
        }
        let mut current = node;
        let mut pos = last;
        while pos > 0 {
            let combinator = compounds[pos].0.unwrap_or(' ');
            let target = &compounds[pos - 1].1;
            if combinator == '>' {
                let parent = match self.nodes[current].parent {
                    Some(value) => value,
                    None => return false,
                };
                if !self.matches_compound(parent, target) {
                    return false;
                }
                current = parent;
            } else {
                let mut candidate = self.nodes[current].parent;
                let mut found: Option<usize> = None;
                while let Some(next) = candidate {
                    if self.matches_compound(next, target) {
                        found = Some(next);
                        break;
                    }
                    candidate = self.nodes[next].parent;
                }
                current = match found {
                    Some(value) => value,
                    None => return false,
                };
            }
            pos -= 1;
        }
        true
    }

    fn inline_value(&self, node: usize, prop: &str) -> Option<String> {
        let style = self.attr(node, "style")?;
        for declaration in parse_declarations(style) {
            if declaration.prop == prop {
                return Some(declaration.value);
            }
        }
        None
    }
}

fn selector_tokens(selector: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut buffer = String::new();
    let mut depth = 0i32;
    for ch in selector.chars() {
        if ch == '(' || ch == '[' {
            depth += 1;
        }
        if ch == ')' || ch == ']' {
            depth -= 1;
        }
        if depth == 0 && ch.is_whitespace() {
            if !buffer.is_empty() {
                tokens.push(buffer.clone());
                buffer.clear();
            }
            continue;
        }
        if depth == 0 && ch == '>' {
            if !buffer.is_empty() {
                tokens.push(buffer.clone());
                buffer.clear();
            }
            tokens.push(">".to_string());
            continue;
        }
        buffer.push(ch);
    }
    if !buffer.is_empty() {
        tokens.push(buffer);
    }
    tokens
}

fn specificity(selector: &str) -> u64 {
    let ids = match Regex::new(r"#[\w-]+") {
        Ok(re) => re.find_iter(selector).count(),
        Err(_) => 0,
    };
    let classes = match Regex::new(r"\.[\w-]+") {
        Ok(re) => re.find_iter(selector).count(),
        Err(_) => 0,
    };
    let attrs = match Regex::new(r"\[[^\]]*\]") {
        Ok(re) => re.find_iter(selector).count(),
        Err(_) => 0,
    };
    let types = match Regex::new(r"(?i)(?:^|[\s>+~])[a-z][\w-]*") {
        Ok(re) => re.find_iter(selector).count(),
        Err(_) => 0,
    };
    (ids as u64) * 10000 + ((classes + attrs) as u64) * 100 + types as u64
}

type Candidate = (u64, usize, usize, String);

fn outranks(candidate: &Candidate, current: Option<&Candidate>) -> bool {
    match current {
        None => true,
        Some(cur) => {
            candidate.0 > cur.0
                || (candidate.0 == cur.0
                    && (candidate.1 > cur.1
                        || (candidate.1 == cur.1 && candidate.2 >= cur.2)))
        }
    }
}

pub fn query_value(
    rules: &[Rule],
    dom: &Dom,
    node: usize,
    prop: &str,
    width: f64,
    height: f64,
    coarse: bool,
) -> Option<String> {
    let target = prop.to_ascii_lowercase();
    let mut best_important: Option<Candidate> = None;
    let mut best_normal: Option<Candidate> = None;
    for rule in rules {
        if !media_matches(&rule.media, width, height, coarse) {
            continue;
        }
        if !dom.matches(node, &rule.selector) {
            continue;
        }
        let score = specificity(&rule.selector);
        for (index, declaration) in rule.declarations.iter().enumerate() {
            if declaration.prop != target {
                continue;
            }
            let candidate = (score, rule.order, index, declaration.value.clone());
            if declaration.important {
                if outranks(&candidate, best_important.as_ref()) {
                    best_important = Some(candidate);
                }
            } else if outranks(&candidate, best_normal.as_ref()) {
                best_normal = Some(candidate);
            }
        }
    }
    if let Some((_, _, _, value)) = best_important {
        return Some(value);
    }
    if let Some(value) = dom.inline_value(node, &target) {
        return Some(value);
    }
    best_normal.map(|(_, _, _, value)| value)
}
