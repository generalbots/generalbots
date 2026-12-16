//! Namespace-aware OOXML XML reader for the fidelity certifier.
//!
//! Unlike the legacy feature extractor, element and attribute names are expanded
//! with their namespace URI (`{uri}local`). Prefix-only rewrites therefore
//! compare equal, while attributes from the relationships namespace remain
//! distinguishable from unprefixed attributes with the same local name.

#[derive(Debug, Clone)]
pub struct XNode {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub text: String,
    pub children: Vec<XNode>,
}

impl XNode {
    pub fn local(&self) -> &str {
        local_of(&self.name)
    }

    pub fn ns(&self) -> &str {
        match self.name.strip_prefix('{') {
            Some(rest) => match rest.split_once('}') {
                Some((ns, _)) => ns,
                None => "",
            },
            None => "",
        }
    }

    pub fn attr(&self, local: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(name, _)| local_of(name) == local)
            .map(|(_, value)| value.as_str())
    }

    pub fn attr_expanded(&self, ns: &str, local: &str) -> Option<&str> {
        let want = format!("{{{}}}", ns);
        self.attrs
            .iter()
            .find(|(name, _)| *name == format!("{}{}", want, local))
            .map(|(_, value)| value.as_str())
    }

    pub fn attr_any_ns(&self, local: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(name, _)| local_of(name) == local)
            .map(|(_, value)| value.as_str())
    }

    pub fn children_local<'a>(&'a self, local: &str) -> Vec<&'a XNode> {
        self.children
            .iter()
            .filter(|child| child.local() == local)
            .collect()
    }

    pub fn descendants(&self) -> Vec<&XNode> {
        let mut out = Vec::new();
        self.collect(&mut out);
        out
    }

    fn collect<'a>(&'a self, out: &mut Vec<&'a XNode>) {
        out.push(self);
        for child in &self.children {
            child.collect(out);
        }
    }

    pub fn find_descendant(&self, local: &str) -> Option<&XNode> {
        if self.local() == local {
            return Some(self);
        }
        for child in &self.children {
            if let Some(found) = child.find_descendant(local) {
                return Some(found);
            }
        }
        None
    }

    pub fn find_descendant_mut(&mut self, local: &str) -> Option<&mut XNode> {
        if self.local() == local {
            return Some(self);
        }
        for child in self.children.iter_mut() {
            if let Some(found) = child.find_descendant_mut(local) {
                return Some(found);
            }
        }
        None
    }

    pub fn children_mut_local<'a>(&'a mut self, local: &str) -> Vec<&'a mut XNode> {
        self.children
            .iter_mut()
            .filter(|child| child.local() == local)
            .collect()
    }
}

pub fn local_of(expanded: &str) -> &str {
    match expanded.rsplit_once('}') {
        Some((_, local)) => local,
        None => expanded,
    }
}

pub fn is_relationship_name(expanded: &str) -> bool {
    match expanded.strip_prefix('{') {
        Some(rest) => match rest.split_once('}') {
            Some((ns, local)) => {
                ns.contains("relationships")
                    && matches!(local, "id" | "embed" | "link")
                    && !ns.contains("package/2006/relationships")
            }
            None => false,
        },
        None => false,
    }
}

pub fn parse_xml_ns(bytes: &[u8]) -> Result<XNode, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "not-utf8".to_string())?;
    let chars: Vec<char> = text.chars().collect();
    let pos = if chars.first() == Some(&'\u{feff}') { 1 } else { 0 };
    let mut base: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    base.insert(
        "xml".to_string(),
        "http://www.w3.org/XML/1998/namespace".to_string(),
    );
    let mut parser = Parser { chars, pos };
    parser.skip_misc()?;
    if parser.peek() != Some('<') {
        return Err("no-root".to_string());
    }
    let root = parser.parse_element(&base)?;
    parser.skip_misc()?;
    if parser.pos != parser.chars.len() {
        return Err("trailing-content".to_string());
    }
    Ok(root)
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn starts(&self, lit: &str) -> bool {
        let lit_chars: Vec<char> = lit.chars().collect();
        if self.pos + lit_chars.len() > self.chars.len() {
            return false;
        }
        (0..lit_chars.len()).all(|i| self.chars[self.pos + i] == lit_chars[i])
    }

    fn advance(&mut self, n: usize) -> Result<(), String> {
        if self.pos + n > self.chars.len() {
            return Err("unexpected-eof".to_string());
        }
        self.pos += n;
        Ok(())
    }

    fn skip_ws(&mut self) {
        while let Some(c) = self.peek() {
            if c.is_whitespace() {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn skip_until(&mut self, lit: &str) -> Result<(), String> {
        while self.pos + lit.chars().count() <= self.chars.len() {
            if self.starts(lit) {
                self.advance(lit.chars().count())?;
                return Ok(());
            }
            self.pos += 1;
        }
        Err("unterminated-construct".to_string())
    }

    fn skip_misc(&mut self) -> Result<(), String> {
        loop {
            self.skip_ws();
            if self.starts("<!--") {
                self.advance(4)?;
                self.skip_until("-->")?;
            } else if self.starts("<?") {
                self.advance(2)?;
                self.skip_until("?>")?;
            } else if self.starts("<!DOCTYPE") || self.starts("<!doctype") {
                let mut depth = 0i32;
                while let Some(c) = self.peek() {
                    self.pos += 1;
                    if c == '[' {
                        depth += 1;
                    } else if c == ']' {
                        depth -= 1;
                    } else if c == '>' && depth <= 0 {
                        break;
                    }
                }
            } else {
                return Ok(());
            }
        }
    }

    fn raw_name(&mut self) -> Result<String, String> {
        let start = self.pos;
        while let Some(c) = self.peek() {
            if c.is_whitespace() || matches!(c, '/' | '>' | '=' | '<') {
                break;
            }
            self.pos += 1;
        }
        if self.pos == start {
            return Err("empty-name".to_string());
        }
        Ok(self.chars[start..self.pos].iter().copied().collect())
    }

    fn decode_entities(&self, raw: &str) -> Result<String, String> {
        let mut out = String::new();
        let mut it = raw.chars().peekable();
        while let Some(c) = it.next() {
            if c != '&' {
                out.push(c);
                continue;
            }
            let mut ent = String::new();
            let mut done = false;
            while let Some(&ec) = it.peek() {
                it.next();
                if ec == ';' {
                    done = true;
                    break;
                }
                if matches!(ec, '&' | '<') || ent.len() > 32 {
                    return Err("bad-entity".to_string());
                }
                ent.push(ec);
            }
            if !done {
                return Err("bad-entity".to_string());
            }
            match ent.as_str() {
                "amp" => out.push('&'),
                "lt" => out.push('<'),
                "gt" => out.push('>'),
                "quot" => out.push('"'),
                "apos" => out.push('\''),
                _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                    let v = u32::from_str_radix(&ent[2..], 16).map_err(|_| "bad-entity")?;
                    out.push(char::from_u32(v).ok_or("bad-entity")?);
                }
                _ if ent.starts_with('#') => {
                    let v = ent[1..].parse::<u32>().map_err(|_| "bad-entity")?;
                    out.push(char::from_u32(v).ok_or("bad-entity")?);
                }
                _ => return Err("bad-entity".to_string()),
            }
        }
        Ok(out)
    }

    fn expand_name(
        &self,
        raw: &str,
        ns: &std::collections::BTreeMap<String, String>,
        is_element: bool,
    ) -> String {
        if let Some((prefix, local)) = raw.split_once(':') {
            if let Some(uri) = ns.get(prefix) {
                return format!("{{{}}}{}", uri, local);
            }
            return raw.to_string();
        }
        if is_element {
            if let Some(uri) = ns.get("") {
                if !uri.is_empty() {
                    return format!("{{{}}}{}", uri, raw);
                }
            }
        }
        raw.to_string()
    }

    fn parse_element(
        &mut self,
        parent_ns: &std::collections::BTreeMap<String, String>,
    ) -> Result<XNode, String> {
        if !self.starts("<") || self.starts("</") || self.starts("<!") || self.starts("<?") {
            return Err("expected-element".to_string());
        }
        self.advance(1)?;
        let raw_element = self.raw_name()?;
        let mut raw_attrs: Vec<(String, String)> = Vec::new();
        let mut self_closing = false;
        loop {
            self.skip_ws();
            if self.starts("/>") {
                self.advance(2)?;
                self_closing = true;
                break;
            }
            if self.starts(">") {
                self.advance(1)?;
                break;
            }
            let aname = self.raw_name()?;
            self.skip_ws();
            if !self.starts("=") {
                return Err("expected-equals".to_string());
            }
            self.advance(1)?;
            self.skip_ws();
            let quote = self.peek().ok_or("unexpected-eof")?;
            if quote != '"' && quote != '\'' {
                return Err("expected-quote".to_string());
            }
            self.advance(1)?;
            let vstart = self.pos;
            while let Some(c) = self.peek() {
                if c == quote {
                    break;
                }
                if c == '<' {
                    return Err("bad-attr".to_string());
                }
                self.pos += 1;
            }
            if self.peek() != Some(quote) {
                return Err("unterminated-attr".to_string());
            }
            let raw_value: String = self.chars[vstart..self.pos].iter().copied().collect();
            self.advance(1)?;
            let value = self.decode_entities(&raw_value)?;
            raw_attrs.push((aname, value));
        }

        let mut ns = parent_ns.clone();
        for (name, value) in &raw_attrs {
            if name == "xmlns" {
                ns.insert(String::new(), value.clone());
            } else if let Some(prefix) = name.strip_prefix("xmlns:") {
                ns.insert(prefix.to_string(), value.clone());
            }
        }

        let mut attrs: Vec<(String, String)> = Vec::new();
        for (name, value) in &raw_attrs {
            if name == "xmlns" || name.starts_with("xmlns:") {
                continue;
            }
            let expanded = self.expand_name(name, &ns, false);
            attrs.push((expanded, value.clone()));
        }
        attrs.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

        let expanded_element = self.expand_name(&raw_element, &ns, true);
        let mut text = String::new();
        let mut children: Vec<XNode> = Vec::new();

        if !self_closing {
            loop {
                if self.pos >= self.chars.len() {
                    return Err("unexpected-eof".to_string());
                }
                if self.starts("</") {
                    self.advance(2)?;
                    let close = self.raw_name()?;
                    self.skip_ws();
                    if !self.starts(">") {
                        return Err("bad-close".to_string());
                    }
                    self.advance(1)?;
                    if close != raw_element {
                        return Err("mismatched-close".to_string());
                    }
                    break;
                }
                if self.starts("<!--") {
                    self.advance(4)?;
                    self.skip_until("-->")?;
                } else if self.starts("<?") {
                    self.advance(2)?;
                    self.skip_until("?>")?;
                } else if self.starts("<![CDATA[") {
                    self.advance(9)?;
                    let start = self.pos;
                    while self.pos < self.chars.len() && !self.starts("]]>") {
                        self.pos += 1;
                    }
                    if !self.starts("]]>") {
                        return Err("unterminated-cdata".to_string());
                    }
                    let seg: String = self.chars[start..self.pos].iter().copied().collect();
                    if children.is_empty() {
                        text.push_str(&seg);
                    }
                    self.advance(3)?;
                } else if self.starts("<!") {
                    self.skip_until(">")?;
                } else if self.starts("<") {
                    let child = self.parse_element(&ns)?;
                    children.push(child);
                } else {
                    let start = self.pos;
                    while let Some(c) = self.peek() {
                        if c == '<' {
                            break;
                        }
                        self.pos += 1;
                    }
                    let raw: String = self.chars[start..self.pos].iter().copied().collect();
                    let decoded = self.decode_entities(&raw)?;
                    if children.is_empty() {
                        text.push_str(&decoded);
                    }
                }
            }
        }

        Ok(XNode {
            name: expanded_element,
            attrs,
            text,
            children,
        })
    }
}
