use super::mini_dom::Document;

impl Document {
    fn parse_compound(part: &str) -> (Option<String>, Option<String>, Vec<String>, Vec<(String, Option<String>)>) {
        let mut tag = None;
        let mut id = None;
        let mut classes = Vec::new();
        let mut attrs = Vec::new();
        let bytes = part.as_bytes();
        let mut index = 0;
        while index < bytes.len() {
            let ch = bytes[index] as char;
            if ch.is_ascii_alphabetic() && tag.is_none() {
                let start = index;
                while index < bytes.len() {
                    let current = bytes[index] as char;
                    if current.is_ascii_alphanumeric() || current == '_' || current == '-' {
                        index += 1;
                    } else {
                        break;
                    }
                }
                tag = Some(part[start..index].to_ascii_lowercase());
            } else if ch == '#' || ch == '.' {
                let kind = ch;
                let start = index + 1;
                index = start;
                while index < bytes.len() {
                    let current = bytes[index] as char;
                    if current.is_ascii_alphanumeric() || current == '_' || current == '-' {
                        index += 1;
                    } else {
                        break;
                    }
                }
                let name = part[start..index].to_string();
                if kind == '#' {
                    id = Some(name);
                } else {
                    classes.push(name);
                }
            } else if ch == '[' {
                let Some(close) = part[index + 1..].find(']') else { break };
                let body = &part[index + 1..index + 1 + close];
                match body.split_once('=') {
                    Some((name, value)) => {
                        let mut value = value.trim().to_string();
                        if (value.starts_with('"') && value.ends_with('"') && value.len() >= 2)
                            || (value.starts_with('\'') && value.ends_with('\'') && value.len() >= 2)
                        {
                            value = value[1..value.len() - 1].to_string();
                        }
                        attrs.push((name.trim().to_lowercase(), Some(value)));
                    }
                    None => attrs.push((body.trim().to_lowercase(), None)),
                }
                index += close + 2;
            } else {
                index += 1;
            }
        }
        (tag, id, classes, attrs)
    }

    fn compound_matches(
        &self,
        idx: usize,
        tag: &Option<String>,
        id: &Option<String>,
        classes: &[String],
        attrs: &[(String, Option<String>)],
    ) -> bool {
        if self.nodes[idx].tag == "#text" {
            return false;
        }
        if let Some(tag) = tag {
            if self.nodes[idx].tag.as_str() != tag.as_str() {
                return false;
            }
        }
        if let Some(id) = id {
            if self.get_attr(idx, "id").as_deref() != Some(id.as_str()) {
                return false;
            }
        }
        for class in classes {
            if !self.class_contains(idx, class) {
                return false;
            }
        }
        for (name, expected) in attrs {
            match self.get_attr(idx, name) {
                None => return false,
                Some(actual) => {
                    if let Some(expected) = expected {
                        if actual.as_str() != expected.as_str() {
                            return false;
                        }
                    }
                }
            }
        }
        true
    }

    fn selector_matches(&self, idx: usize, selector: &str) -> bool {
        let mut depth = 0usize;
        let mut start = 0usize;
        let mut groups = Vec::new();
        for (pos, ch) in selector.char_indices() {
            match ch {
                '[' => depth += 1,
                ']' => depth = depth.saturating_sub(1),
                ',' if depth == 0 => {
                    groups.push(selector[start..pos].trim().to_string());
                    start = pos + 1;
                }
                _ => {}
            }
        }
        if start <= selector.len() {
            groups.push(selector[start..].trim().to_string());
        }
        for group in groups {
            if group.is_empty() {
                continue;
            }
            let (tag, id, classes, attrs) = Self::parse_compound(&group);
            if self.compound_matches(idx, &tag, &id, &classes, &attrs) {
                return true;
            }
        }
        false
    }

    fn collect_matching(&self, node: usize, selector: &str, out: &mut Vec<usize>) {
        for child in &self.nodes[node].children {
            if *child >= self.nodes.len() || self.nodes[*child].tag == "#text" {
                continue;
            }
            if self.selector_matches(*child, selector) {
                out.push(*child);
            }
            self.collect_matching(*child, selector, out);
        }
    }

    pub fn query_all(&self, root: usize, selector: &str) -> Vec<usize> {
        let mut out = Vec::new();
        self.collect_matching(root, selector, &mut out);
        out
    }

    pub fn query(&self, root: usize, selector: &str) -> Option<usize> {
        self.query_all(root, selector).into_iter().next()
    }

    pub fn closest(&self, idx: usize, selector: &str) -> Option<usize> {
        let mut node = Some(idx);
        while let Some(current) = node {
            if self.nodes[current].tag != "#text" && self.selector_matches(current, selector) {
                return Some(current);
            }
            node = self.nodes[current].parent;
        }
        None
    }
}
