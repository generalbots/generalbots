//! Minimal namespace-aware XML reader for OOXML control parts (#4250).
//!
//! The preserving paths used to find slide ids and relationships by literal
//! prefixes (`<p:sldId `, `<Relationship `, `Id="`). Legal XML whitespace,
//! single-quoted attributes, multiline tags and namespace aliases therefore
//! dropped entries. This reader keeps byte spans and resolves namespaces through
//! `xmlns` declarations, while still accepting the prefix-only synthetic
//! fixtures older tests build without declarations.

use std::collections::HashMap;

pub(crate) const PRESENTATION_NS: &str =
    "http://schemas.openxmlformats.org/presentationml/2006/main";
pub(crate) const DRAWING_NS: &str =
    "http://schemas.openxmlformats.org/drawingml/2006/main";
pub(crate) const OFFICE_REL_NS: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
pub(crate) const PACKAGE_REL_NS: &str =
    "http://schemas.openxmlformats.org/package/2006/relationships";
pub(crate) const CHART_NS: &str =
    "http://schemas.openxmlformats.org/drawingml/2006/chart";
pub(crate) const DIAGRAM_NS: &str =
    "http://schemas.openxmlformats.org/drawingml/2006/diagram";
const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Attribute {
    pub prefix: String,
    pub local: String,
    pub namespace: Option<String>,
    pub value: String,
    /// Byte range of the raw attribute value in the parsed XML.
    pub value_start: usize,
    pub value_end: usize,
}

impl Attribute {
    pub fn qname(&self) -> String {
        if self.prefix.is_empty() {
            self.local.clone()
        } else {
            format!("{}:{}", self.prefix, self.local)
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Element {
    pub qname: String,
    pub prefix: String,
    pub local: String,
    pub namespace: Option<String>,
    pub attrs: Vec<Attribute>,
    /// Byte offset of `<`.
    pub start: usize,
    /// Byte offset just after the opening `>`.
    pub open_end: usize,
    /// Byte offset of the matching `</...>` (`None` for self-closing/empty).
    pub close_start: Option<usize>,
    /// Byte offset just after the closing tag (or `open_end` if self-closing).
    pub end: usize,
    pub self_closing: bool,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
}

pub(crate) struct Document {
    pub elements: Vec<Element>,
    pub roots: Vec<usize>,
}

#[derive(Debug, Clone, Default)]
struct Scope {
    default_ns: Option<String>,
    prefixes: HashMap<String, String>,
}

impl Document {
    pub fn parse(xml: &str) -> Result<Self, String> {
        let mut elements: Vec<Element> = Vec::new();
        let mut roots: Vec<usize> = Vec::new();
        let mut stack: Vec<(usize, Scope)> = Vec::new();
        let mut i = 0usize;
        let len = xml.len();
        while i < len {
            let Some(offset) = xml[i..].find('<') else {
                break;
            };
            i += offset;
            let rest = &xml[i..];
            if rest.starts_with("<!--") {
                let end = rest.find("-->").ok_or_else(|| "unterminated XML comment".to_string())?;
                i += end + 3;
                continue;
            }
            if rest.starts_with("<![CDATA[") {
                let end = rest
                    .find("]]>")
                    .ok_or_else(|| "unterminated CDATA section".to_string())?;
                i += end + 3;
                continue;
            }
            if rest.starts_with("<?") {
                let end = rest
                    .find("?>")
                    .ok_or_else(|| "unterminated processing instruction".to_string())?;
                i += end + 2;
                continue;
            }
            if rest.starts_with("<!") {
                let end = rest.find('>').ok_or_else(|| "unterminated declaration".to_string())?;
                i += end + 1;
                continue;
            }
            if rest.starts_with("</") {
                let tag_start = i;
                let mut cursor = i + 2;
                let name = parse_name(xml, &mut cursor)?;
                skip_ws(xml, &mut cursor);
                if !xml[cursor..].starts_with('>') {
                    return Err(format!("malformed closing tag </{name}> at byte {tag_start}"));
                }
                cursor += 1;
                let Some((index, _scope)) = stack.pop() else {
                    return Err(format!("closing tag </{name}> has no opening tag"));
                };
                if elements[index].qname != name {
                    return Err(format!(
                        "mismatched closing tag </{name}> for <{}>",
                        elements[index].qname
                    ));
                }
                elements[index].close_start = Some(tag_start);
                elements[index].end = cursor;
                i = cursor;
                continue;
            }
            // Opening tag.
            let tag_start = i;
            let mut cursor = i + 1;
            let qname = parse_name(xml, &mut cursor)?.to_string();
            let mut raw_attrs: Vec<(String, String, String, usize, usize)> = Vec::new();
            let mut self_closing = false;
            let open_end;
            loop {
                skip_ws(xml, &mut cursor);
                if xml[cursor..].starts_with("/>") {
                    self_closing = true;
                    open_end = cursor + 2;
                    break;
                }
                if xml[cursor..].starts_with('>') {
                    open_end = cursor + 1;
                    break;
                }
                if cursor >= len {
                    return Err(format!("unterminated tag <{qname}> at byte {tag_start}"));
                }
                let attr_name = parse_name(xml, &mut cursor)?.to_string();
                skip_ws(xml, &mut cursor);
                if !xml[cursor..].starts_with('=') {
                    return Err(format!("attribute {attr_name} has no '=' in <{qname}>"));
                }
                cursor += 1;
                skip_ws(xml, &mut cursor);
                let quote = xml[cursor..].chars().next().filter(|c| *c == '"' || *c == '\'');
                let Some(quote) = quote else {
                    return Err(format!("attribute {attr_name} is not quoted in <{qname}>"));
                };
                cursor += quote.len_utf8();
                let value_start = cursor;
                let value_end = xml[cursor..]
                    .find(quote)
                    .map(|at| cursor + at)
                    .ok_or_else(|| format!("unterminated attribute {attr_name} in <{qname}>"))?;
                let raw_value = xml[value_start..value_end].to_string();
                raw_attrs.push((
                    attr_name,
                    raw_value,
                    quote.to_string(),
                    value_start,
                    value_end,
                ));
                cursor = value_end + quote.len_utf8();
            }
            let mut scope = stack
                .last()
                .map(|(_, scope)| scope.clone())
                .unwrap_or_default();
            for (name, value, _quote, _, _) in &raw_attrs {
                if name == "xmlns" {
                    scope.default_ns = if value.is_empty() {
                        None
                    } else {
                        Some(value.clone())
                    };
                } else if let Some(prefix) = name.strip_prefix("xmlns:") {
                    scope.prefixes.insert(prefix.to_string(), value.clone());
                }
            }
            let (prefix, local) = split_qname(&qname);
            let namespace = resolve_prefix(&scope, &prefix);
            let mut attrs = Vec::new();
            for (name, value, _quote, value_start, value_end) in raw_attrs {
                if name == "xmlns" || name.starts_with("xmlns:") {
                    continue;
                }
                let (attr_prefix, attr_local) = split_qname(&name);
                let attr_ns = if attr_prefix.is_empty() {
                    None
                } else {
                    resolve_prefix(&scope, &attr_prefix)
                };
                attrs.push(Attribute {
                    prefix: attr_prefix,
                    local: attr_local,
                    namespace: attr_ns,
                    value: decode_entities(&value),
                    value_start,
                    value_end,
                });
            }
            let parent = stack.last().map(|(index, _)| *index);
            let index = elements.len();
            elements.push(Element {
                qname,
                prefix,
                local,
                namespace,
                attrs,
                start: tag_start,
                open_end,
                close_start: None,
                end: open_end,
                self_closing,
                parent,
                children: Vec::new(),
            });
            match parent {
                Some(parent) => elements[parent].children.push(index),
                None => roots.push(index),
            }
            if !self_closing {
                stack.push((index, scope));
            }
            i = open_end;
        }
        if let Some((index, _)) = stack.pop() {
            return Err(format!(
                "unclosed element <{}> at byte {}",
                elements[index].qname, elements[index].start
            ));
        }
        Ok(Self { elements, roots })
    }

    pub fn root(&self) -> Option<&Element> {
        self.roots.first().and_then(|index| self.elements.get(*index))
    }

    pub fn element(&self, index: usize) -> Option<&Element> {
        self.elements.get(index)
    }

    pub fn children(&self, index: usize) -> impl Iterator<Item = (usize, &Element)> {
        self.elements
            .get(index)
            .into_iter()
            .flat_map(|element| element.children.iter())
            .filter_map(|child| self.elements.get(*child).map(|element| (*child, element)))
    }

    /// First direct child with the expected local name and namespace (or an
    /// undeclared namespace on a synthetic fixture).
    pub fn child_in_ns(&self, parent: usize, local: &str, ns: &str) -> Option<(usize, &Element)> {
        self.children(parent)
            .find(|(_, element)| element_matches(element, local, ns))
    }

    pub fn descendants(&self, root: usize) -> Vec<(usize, &Element)> {
        let mut out = Vec::new();
        let mut stack = Vec::new();
        if let Some(element) = self.elements.get(root) {
            for child in element.children.iter().rev() {
                stack.push(*child);
            }
        }
        while let Some(index) = stack.pop() {
            if let Some(element) = self.elements.get(index) {
                out.push((index, element));
                for child in element.children.iter().rev() {
                    stack.push(*child);
                }
            }
        }
        out
    }

    pub fn descend_in_ns(
        &self,
        root: usize,
        local: &str,
        ns: &str,
    ) -> Option<(usize, &Element)> {
        self.descendants(root)
            .into_iter()
            .find(|(_, element)| element_matches(element, local, ns))
    }

    pub fn root_in_ns(&self, local: &str, ns: &str) -> Option<(usize, &Element)> {
        self.roots.iter().find_map(|index| {
            self.elements
                .get(*index)
                .filter(|element| element_matches(element, local, ns))
                .map(|element| (*index, element))
        })
    }
}

pub(crate) fn element_matches(element: &Element, local: &str, ns: &str) -> bool {
    element.local == local && element.namespace.as_deref().map_or(true, |value| value == ns)
}

pub(crate) fn attr_unprefixed<'a>(element: &'a Element, local: &str) -> Option<&'a str> {
    element
        .attrs
        .iter()
        .find(|attr| attr.prefix.is_empty() && attr.local == local)
        .map(|attr| attr.value.as_str())
}

pub(crate) fn attr_any_local<'a>(element: &'a Element, local: &str) -> Option<&'a str> {
    element
        .attrs
        .iter()
        .find(|attr| attr.local == local)
        .map(|attr| attr.value.as_str())
}

/// Attribute in a specific namespace, with a fallback for undeclared prefixes
/// in hand-written fixtures (`r:id` without an `xmlns:r`).
pub(crate) fn attr_in_ns<'a>(
    element: &'a Element,
    local: &str,
    ns: &str,
) -> Option<&'a str> {
    element
        .attrs
        .iter()
        .find(|attr| {
            attr.local == local
                && match attr.namespace.as_deref() {
                    Some(value) => value == ns,
                    None => !attr.prefix.is_empty(),
                }
        })
        .map(|attr| attr.value.as_str())
}

pub(crate) fn decode_entities(raw: &str) -> String {
    if !raw.contains('&') {
        return raw.to_string();
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find(';') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let entity = &after[..end];
        let decoded = match entity {
            "lt" => Some('<'),
            "gt" => Some('>'),
            "amp" => Some('&'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            other if other.starts_with("#x") || other.starts_with("#X") => {
                u32::from_str_radix(&other[2..], 16).ok().and_then(char::from_u32)
            }
            other if other.starts_with('#') => other[1..]
                .parse::<u32>()
                .ok()
                .and_then(char::from_u32),
            _ => None,
        };
        match decoded {
            Some(ch) => out.push(ch),
            None => {
                out.push('&');
                out.push_str(entity);
                out.push(';');
            }
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

pub(crate) fn escape_attr(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn parse_name<'a>(xml: &'a str, cursor: &mut usize) -> Result<&'a str, String> {
    let start = *cursor;
    while *cursor < xml.len() {
        let byte = xml.as_bytes()[*cursor];
        if byte.is_ascii_whitespace() || matches!(byte, b'/' | b'>' | b'=' | b'<' | b'"' | b'\'') {
            break;
        }
        *cursor += 1;
    }
    if *cursor == start {
        return Err(format!("expected an XML name at byte {start}"));
    }
    Ok(&xml[start..*cursor])
}

fn skip_ws(xml: &str, cursor: &mut usize) {
    while *cursor < xml.len() && xml.as_bytes()[*cursor].is_ascii_whitespace() {
        *cursor += 1;
    }
}

fn split_qname(name: &str) -> (String, String) {
    match name.split_once(':') {
        Some((prefix, local)) => (prefix.to_string(), local.to_string()),
        None => (String::new(), name.to_string()),
    }
}

fn resolve_prefix(scope: &Scope, prefix: &str) -> Option<String> {
    if prefix.is_empty() {
        scope.default_ns.clone()
    } else if prefix == "xml" {
        Some(XML_NS.to_string())
    } else {
        scope.prefixes.get(prefix).cloned()
    }
}

/// Resolves a relationship target against the source part's directory.
pub(crate) fn resolve_part_target(owner_part: &str, target: &str) -> String {
    let target = target.split('#').next().unwrap_or(target);
    let target = percent_decode(&target.replace('\\', "/"));
    if target.starts_with('/') {
        return normalize_segments(target.trim_start_matches('/'));
    }
    let base = owner_part
        .rsplit_once('/')
        .map(|(directory, _)| directory)
        .unwrap_or("");
    let joined = if base.is_empty() {
        target
    } else {
        format!("{base}/{target}")
    };
    normalize_segments(&joined)
}

fn normalize_segments(path: &str) -> String {
    let mut segments: Vec<&str> = Vec::new();
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            other => segments.push(other),
        }
    }
    segments.join("/")
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let high = hex_value(bytes[i + 1]);
            let low = hex_value(bytes[i + 2]);
            if let (Some(high), Some(low)) = (high, low) {
                out.push((high << 4) | low);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whitespace_single_quotes_and_aliases_resolve_namespaces() {
        let xml = "<x:presentation xmlns:x=\"http://schemas.openxmlformats.org/presentationml/2006/main\" \
            xmlns:rel=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
            <x:sldIdLst><x:sldId\n\tid='256' rel:id = 'rId7'/></x:sldIdLst></x:presentation>";
        let doc = Document::parse(xml).expect("parse");
        let (_, root) = doc.root_in_ns("presentation", PRESENTATION_NS).expect("root");
        assert_eq!(root.prefix, "x");
        let (list_id, _) = doc.child_in_ns(0, "sldIdLst", PRESENTATION_NS).expect("list");
        let (_, entry) = doc.child_in_ns(list_id, "sldId", PRESENTATION_NS).expect("entry");
        assert_eq!(attr_unprefixed(entry, "id"), Some("256"));
        assert_eq!(attr_in_ns(entry, "id", OFFICE_REL_NS), Some("rId7"));
    }

    #[test]
    fn relationship_targets_resolve_relative_to_the_owner_part() {
        assert_eq!(
            resolve_part_target("ppt/presentation.xml", "slides/slide1.xml"),
            "ppt/slides/slide1.xml"
        );
        assert_eq!(
            resolve_part_target("ppt/slides/slide1.xml", "../notesSlides/notesSlide1.xml"),
            "ppt/notesSlides/notesSlide1.xml"
        );
        assert_eq!(
            resolve_part_target("ppt/slides/slide1.xml", "/ppt/media/image%201.png#frag"),
            "ppt/media/image 1.png"
        );
    }
}
