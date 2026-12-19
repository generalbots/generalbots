//! Minimal HTML parser matching the tolerant tree builder used by markup.py.

use crate::paths::collapse;
use std::collections::BTreeMap;

const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];
const SKIP_TAGS: &[&str] = &["script", "style", "dialog", "template", "svg", "noscript"];
const SKIP_CLASSES: &[&str] = &[
    "modal", "dialog", "popover", "dropdown", "drawer", "toast", "overlay",
];

pub struct Node {
    pub tag: String,
    pub attrs: BTreeMap<String, String>,
    pub children: Vec<usize>,
    pub texts: Vec<String>,
    pub parent: Option<usize>,
}

pub struct Dom {
    pub nodes: Vec<Node>,
}

impl Default for Dom {
    fn default() -> Self {
        Self::new()
    }
}

impl Dom {
    pub fn new() -> Self {
        Self {
            nodes: vec![Node {
                tag: "#root".to_owned(),
                attrs: BTreeMap::new(),
                children: Vec::new(),
                texts: Vec::new(),
                parent: None,
            }],
        }
    }

    pub fn node(&self, id: usize) -> &Node {
        &self.nodes[id]
    }

    pub fn text(&self, id: usize) -> String {
        let mut parts = self.nodes[id].texts.clone();
        for child in &self.nodes[id].children {
            parts.push(self.text(*child));
        }
        collapse(&parts.join(" "))
    }

    pub fn walk_ids(&self, roots: &[usize]) -> Vec<usize> {
        fn visit(dom: &Dom, id: usize, out: &mut Vec<usize>) {
            out.push(id);
            for child in &dom.nodes[id].children {
                visit(dom, *child, out);
            }
        }
        let mut out = Vec::new();
        for root in roots {
            visit(self, *root, &mut out);
        }
        out
    }

    pub fn walk_all(&self) -> Vec<usize> {
        self.walk_ids(&[0])
    }
}

fn is_void(tag: &str) -> bool {
    VOID.contains(&tag)
}

fn should_skip(tag: &str, attrs: &BTreeMap<String, String>) -> bool {
    if SKIP_TAGS.contains(&tag) {
        return true;
    }
    let classes = attrs.get("class").map_or("", |value| value.as_str());
    classes
        .split_whitespace()
        .any(|class| SKIP_CLASSES.contains(&class))
}

struct Builder<'a> {
    dom: &'a mut Dom,
    stack: Vec<usize>,
    skipped: Vec<String>,
}

impl<'a> Builder<'a> {
    fn start_tag(&mut self, tag: String, attrs: BTreeMap<String, String>) {
        if !self.skipped.is_empty() {
            if !is_void(&tag) {
                self.skipped.push(tag);
            }
            return;
        }
        if should_skip(&tag, &attrs) {
            if !is_void(&tag) {
                self.skipped.push(tag);
            }
            return;
        }
        let parent = match self.stack.last() {
            Some(parent) => *parent,
            None => 0,
        };
        let id = self.dom.nodes.len();
        self.dom.nodes.push(Node {
            tag: tag.clone(),
            attrs,
            children: Vec::new(),
            texts: Vec::new(),
            parent: Some(parent),
        });
        self.dom.nodes[parent].children.push(id);
        if !is_void(&tag) {
            self.stack.push(id);
        }
    }

    fn end_tag(&mut self, tag: &str) {
        if !self.skipped.is_empty() {
            if self.skipped.last().map(String::as_str) == Some(tag) {
                self.skipped.pop();
            }
            return;
        }
        for index in (1..self.stack.len()).rev() {
            if self.dom.nodes[self.stack[index]].tag.as_str() == tag {
                self.stack.truncate(index);
                return;
            }
        }
    }

    fn data(&mut self, data: &str) {
        if !self.skipped.is_empty() || data.trim().is_empty() {
            return;
        }
        let parent = match self.stack.last() {
            Some(parent) => *parent,
            None => 0,
        };
        self.dom.nodes[parent].texts.push(data.to_owned());
    }
}

fn named_entity(name: &str) -> Option<&'static str> {
    Some(match name {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => "\u{a0}",
        "times" => "\u{d7}",
        "middot" => "\u{b7}",
        "hellip" => "\u{2026}",
        "mdash" => "\u{2014}",
        "ndash" => "\u{2013}",
        "copy" => "\u{a9}",
        "reg" => "\u{ae}",
        "trade" => "\u{2122}",
        "laquo" => "\u{ab}",
        "raquo" => "\u{bb}",
        "bull" => "\u{2022}",
        "lsquo" => "\u{2018}",
        "rsquo" => "\u{2019}",
        "ldquo" => "\u{201c}",
        "rdquo" => "\u{201d}",
        "minus" => "\u{2212}",
        "divide" => "\u{f7}",
        "deg" => "\u{b0}",
        "plusmn" => "\u{b1}",
        "frac12" => "\u{bd}",
        "frac14" => "\u{bc}",
        "frac34" => "\u{be}",
        "sup1" => "\u{b9}",
        "sup2" => "\u{b2}",
        "sup3" => "\u{b3}",
        "rarr" => "\u{2192}",
        "larr" => "\u{2190}",
        "uarr" => "\u{2191}",
        "darr" => "\u{2193}",
        "sol" => "/",
        "colon" => ":",
        "rbrace" => "}",
        "lbrace" => "{",
        "vert" => "|",
        "ensp" => "\u{2002}",
        "emsp" => "\u{2003}",
        "thinsp" => "\u{2009}",
        "zwnj" => "\u{200c}",
        "zwj" => "\u{200d}",
        "check" => "\u{2713}",
        "cross" => "\u{2717}",
        _ => return None,
    })
}

fn numeric_char(value: u32) -> char {
    if value == 0 || value > 0x10FFFF || (0xD800..=0xDFFF).contains(&value) {
        return '\u{fffd}';
    }
    char::from_u32(value).unwrap_or('\u{fffd}')
}

pub fn unescape_html(input: &str) -> String {
    if !input.contains('&') {
        return input.to_owned();
    }
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] != b'&' {
            let start = index;
            while index < bytes.len() && bytes[index] != b'&' {
                index += 1;
            }
            out.push_str(&input[start..index]);
            continue;
        }
        let rest = &input[index + 1..];
        let semi = rest.find(';');
        let mut consumed = None;
        if let Some(end) = semi.filter(|end| *end > 0 && *end <= 40) {
            let token = &rest[..end];
            if let Some(number) = token.strip_prefix('#') {
                let parsed = if let Some(hex) = number.strip_prefix('x').or_else(|| number.strip_prefix('X')) {
                    u32::from_str_radix(hex, 16).ok()
                } else {
                    number.parse::<u32>().ok()
                };
                if let Some(value) = parsed {
                    out.push(numeric_char(value));
                    consumed = Some(index + 1 + end + 1);
                }
            } else if let Some(value) = named_entity(token) {
                out.push_str(value);
                consumed = Some(index + 1 + end + 1);
            }
        }
        if let Some(next) = consumed {
            index = next;
        } else {
            out.push('&');
            index += 1;
        }
    }
    out
}

fn find_ci(haystack: &[u8], start: usize, needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || start >= haystack.len() || needle.len() > haystack.len() - start {
        return None;
    }
    (start..=haystack.len() - needle.len()).find(|&offset| {
        haystack[offset..offset + needle.len()]
            .iter()
            .zip(needle.iter())
            .all(|(left, right)| left.to_ascii_lowercase() == *right)
    })
}

fn is_ascii_alpha(byte: u8) -> bool {
    byte.is_ascii_alphabetic()
}

fn skip_ws(bytes: &[u8], mut pos: usize) -> usize {
    while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
        pos += 1;
    }
    pos
}

pub fn parse_into(dom: &mut Dom, root: usize, text: &str) {
    let bytes = text.as_bytes();
    let mut pos = 0usize;
    let mut builder = Builder {
        dom,
        stack: vec![root],
        skipped: Vec::new(),
    };
    while pos < bytes.len() {
        if bytes[pos] != b'<' {
            let start = pos;
            while pos < bytes.len() && bytes[pos] != b'<' {
                pos += 1;
            }
            let data = unescape_html(&text[start..pos]);
            builder.data(&data);
            continue;
        }
        if text[pos..].starts_with("<!--") {
            match text[pos + 4..].find("-->") {
                Some(offset) => pos = pos + 4 + offset + 3,
                None => pos = bytes.len(),
            }
            continue;
        }
        if text[pos..].starts_with("<![CDATA[") {
            match text[pos + 9..].find("]]>") {
                Some(offset) => pos = pos + 9 + offset + 3,
                None => pos = bytes.len(),
            }
            continue;
        }
        if text[pos..].starts_with("<!") || text[pos..].starts_with("<?") {
            match text[pos..].find('>') {
                Some(offset) => pos = pos + offset + 1,
                None => pos = bytes.len(),
            }
            continue;
        }
        if text[pos..].starts_with("</") {
            let mut cursor = skip_ws(bytes, pos + 2);
            let start = cursor;
            while cursor < bytes.len()
                && !bytes[cursor].is_ascii_whitespace()
                && bytes[cursor] != b'>'
                && bytes[cursor] != b'/'
            {
                cursor += 1;
            }
            let tag = text[start..cursor].to_ascii_lowercase();
            while cursor < bytes.len() && bytes[cursor] != b'>' {
                cursor += 1;
            }
            pos = (cursor + 1).min(bytes.len());
            if !tag.is_empty() {
                builder.end_tag(&tag);
            }
            continue;
        }
        let next_is_alpha = pos + 1 < bytes.len() && is_ascii_alpha(bytes[pos + 1]);
        if !next_is_alpha {
            builder.data("<");
            pos += 1;
            continue;
        }
        let mut cursor = pos + 1;
        let start = cursor;
        while cursor < bytes.len()
            && !bytes[cursor].is_ascii_whitespace()
            && bytes[cursor] != b'>'
            && bytes[cursor] != b'/'
        {
            cursor += 1;
        }
        let tag = text[start..cursor].to_ascii_lowercase();
        let mut attrs: BTreeMap<String, String> = BTreeMap::new();
        let mut self_closing = false;
        loop {
            cursor = skip_ws(bytes, cursor);
            if cursor >= bytes.len() {
                break;
            }
            if bytes[cursor] == b'>' {
                cursor += 1;
                break;
            }
            if bytes[cursor] == b'/' {
                if cursor + 1 < bytes.len() && bytes[cursor + 1] == b'>' {
                    self_closing = true;
                    cursor += 2;
                    break;
                }
                cursor += 1;
                continue;
            }
            let name_start = cursor;
            while cursor < bytes.len()
                && !bytes[cursor].is_ascii_whitespace()
                && bytes[cursor] != b'='
                && bytes[cursor] != b'/'
                && bytes[cursor] != b'>'
            {
                cursor += 1;
            }
            if cursor == name_start {
                cursor += 1;
                continue;
            }
            let name = text[name_start..cursor].to_ascii_lowercase();
            cursor = skip_ws(bytes, cursor);
            let mut value = String::new();
            if cursor < bytes.len() && bytes[cursor] == b'=' {
                cursor += 1;
                cursor = skip_ws(bytes, cursor);
                if cursor < bytes.len() && (bytes[cursor] == b'"' || bytes[cursor] == b'\'') {
                    let quote = bytes[cursor];
                    cursor += 1;
                    let value_start = cursor;
                    while cursor < bytes.len() && bytes[cursor] != quote {
                        cursor += 1;
                    }
                    value = unescape_html(&text[value_start..cursor]);
                    if cursor < bytes.len() {
                        cursor += 1;
                    }
                } else {
                    let value_start = cursor;
                    while cursor < bytes.len()
                        && !bytes[cursor].is_ascii_whitespace()
                        && bytes[cursor] != b'>'
                    {
                        cursor += 1;
                    }
                    value = unescape_html(&text[value_start..cursor]);
                }
            }
            attrs.insert(name, value);
        }
        pos = cursor;
        builder.start_tag(tag.clone(), attrs);
        if self_closing {
            builder.end_tag(&tag);
        }
        if tag == "script" || tag == "style" {
            let needle: &[u8] = if tag == "script" {
                b"</script"
            } else {
                b"</style"
            };
            match find_ci(bytes, pos, needle) {
                Some(offset) => pos = offset,
                None => pos = bytes.len(),
            }
        }
    }
}
