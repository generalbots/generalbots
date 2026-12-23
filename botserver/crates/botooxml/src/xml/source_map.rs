//! Lossless, byte-exact XML source map.
//!
//! The parser records every element, attribute, text node, CDATA section,
//! comment and processing instruction with exact raw byte spans, while also
//! exposing decoded values and resolved namespaces. It is intentionally small
//! and strict: UTF-8 only (optional BOM preserved), no DTDs or custom entities,
//! no external references, and every prefix must be declared.

use crate::error::CoreError;
use crate::limits::Limits;
use crate::xml::namespaces::{validate_qname, NamespaceStack, XMLNS_NAMESPACE};

/// Whether a text node came from character data or a CDATA section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextKind {
    Text,
    CData,
}

/// Whether a miscellaneous node is a comment or a processing instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MiscKind {
    Comment,
    ProcessingInstruction,
}

/// One attribute with raw and decoded views plus resolved namespace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XmlAttribute {
    pub raw_name: String,
    pub prefix: Option<String>,
    pub local: String,
    pub namespace_uri: Option<String>,
    /// Raw byte offset of the value between the quotes.
    pub raw_value_start: usize,
    /// Raw byte offset just after the value (the closing quote position).
    pub raw_value_end: usize,
    /// Decoded attribute value.
    pub value: String,
    pub is_namespace_decl: bool,
}

/// One element with exact byte spans and tree links.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XmlElement {
    pub index: usize,
    pub parent: Option<usize>,
    pub depth: usize,
    pub raw_name: String,
    pub prefix: Option<String>,
    pub local: String,
    pub namespace_uri: Option<String>,
    /// Byte offset of `<`.
    pub start: usize,
    /// Byte offset just after the start tag's `>` or `/>`.
    pub open_end: usize,
    /// Byte offset of `</` for non-empty elements.
    pub close_start: Option<usize>,
    /// Byte offset just after the element (including its end tag).
    pub end: usize,
    pub self_closing: bool,
    pub attributes: Vec<XmlAttribute>,
    pub children: Vec<usize>,
    /// Direct text/CDATA children, in document order.
    pub text_nodes: Vec<usize>,
}

/// One text or CDATA node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XmlText {
    pub index: usize,
    pub parent: usize,
    pub kind: TextKind,
    /// Raw byte offset in the source where the text starts.
    pub start: usize,
    /// Raw byte offset where the text ends.
    pub end: usize,
    /// Decoded value (entity references resolved for Text).
    pub value: String,
}

/// Comment or processing instruction span.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XmlMisc {
    pub start: usize,
    pub end: usize,
    pub kind: MiscKind,
    pub value: String,
}

/// Owns the original bytes and a lossless structural map over them.
#[derive(Debug, Clone)]
pub struct XmlSourceMap {
    source: Vec<u8>,
    pub has_bom: bool,
    pub root: usize,
    pub elements: Vec<XmlElement>,
    pub texts: Vec<XmlText>,
    pub misc: Vec<XmlMisc>,
}

impl XmlSourceMap {
    /// Parses and validates a standalone UTF-8 XML document.
    pub fn parse(source: &[u8], limits: &Limits) -> Result<Self, CoreError> {
        limits.check_input_len(source.len())?;
        if source.starts_with(&[0xFF, 0xFE])
            || source.starts_with(&[0xFE, 0xFF])
            || source.starts_with(&[0x00, 0x00, 0xFE, 0xFF])
            || source.starts_with(&[0xFF, 0xFE, 0x00, 0x00])
        {
            return Err(CoreError::UnsupportedEncoding(
                "UTF-16/UTF-32 BOM is not supported",
            ));
        }
        let text = std::str::from_utf8(source)
            .map_err(|_| CoreError::UnsupportedEncoding("XML must be valid UTF-8"))?;
        for ch in text.chars() {
            if !is_xml_char(ch) {
                return Err(CoreError::InvalidXml("illegal XML character"));
            }
        }
        let (has_bom, document_start) = if source.starts_with(&[0xEF, 0xBB, 0xBF]) {
            (true, 3)
        } else {
            (false, 0)
        };
        let initial_work = source.len() as u64;
        if initial_work > limits.max_xml_work_units {
            return Err(CoreError::Limit {
                counter: "xml_work_units",
                limit: limits.max_xml_work_units,
                found: initial_work,
            });
        }
        let mut parser = Parser {
            source,
            text,
            pos: document_start,
            document_start,
            limits,
            work: initial_work,
            nodes: 0,
            namespaces: NamespaceStack::new(),
            elements: Vec::new(),
            texts: Vec::new(),
            misc: Vec::new(),
        };

        let mut root: Option<usize> = None;
        while parser.pos < source.len() {
            parser.skip_whitespace();
            if parser.pos >= source.len() {
                break;
            }
            if parser.source[parser.pos] != b'<' {
                return Err(CoreError::InvalidXml("text outside the root element"));
            }
            if parser.starts_with(b"<?") {
                parser.parse_processing_instruction()?;
                continue;
            }
            if parser.starts_with(b"<!--") {
                parser.parse_comment()?;
                continue;
            }
            if parser.starts_with(b"<!") {
                return Err(CoreError::InvalidXml(
                    "DTDs and markup declarations are not allowed",
                ));
            }
            if parser.starts_with(b"</") {
                return Err(CoreError::InvalidXml("unexpected end tag"));
            }
            if root.is_some() {
                return Err(CoreError::InvalidXml("multiple root elements"));
            }
            let element = parser.parse_element(None)?;
            root = Some(element);
        }
        let root = root.ok_or(CoreError::InvalidXml("missing root element"))?;
        if !parser.namespaces.is_empty() {
            return Err(CoreError::InvalidXml("unbalanced namespace scopes"));
        }

        Ok(Self {
            source: source.to_vec(),
            has_bom,
            root,
            elements: parser.elements,
            texts: parser.texts,
            misc: parser.misc,
        })
    }

    /// The exact original bytes.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.source
    }

    /// Byte length of the original source.
    #[must_use]
    pub fn len(&self) -> usize {
        self.source.len()
    }

    /// True when the source is empty (never true for a parsed document).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.source.is_empty()
    }

    /// Returns an element by index.
    #[must_use]
    pub fn element(&self, index: usize) -> Option<&XmlElement> {
        self.elements.get(index)
    }

    /// Returns a text/CDATA node by index.
    #[must_use]
    pub fn text(&self, index: usize) -> Option<&XmlText> {
        self.texts.get(index)
    }

    /// Returns raw bytes for an exact span.
    pub fn raw_span(&self, start: usize, end: usize) -> Result<&[u8], CoreError> {
        if start > end || end > self.source.len() {
            return Err(CoreError::InvalidXml("span out of bounds"));
        }
        Ok(&self.source[start..end])
    }

    /// Maps a byte offset in the decoded value of a text node back to the
    /// exact byte offset in the raw source.
    ///
    /// Offsets inside a decoded character or entity are refused as ambiguous.
    pub fn decoded_to_raw_offset(
        &self,
        text_index: usize,
        decoded_offset: usize,
    ) -> Result<usize, CoreError> {
        let node = self
            .texts
            .get(text_index)
            .ok_or(CoreError::InvalidXml("unknown text node"))?;
        if decoded_offset > node.value.len() || !node.value.is_char_boundary(decoded_offset) {
            return Err(CoreError::InvalidXml(
                "ambiguous or unsupported decoded span boundary",
            ));
        }
        if node.kind == TextKind::CData {
            if !self
                .source
                .get(node.start..node.start + decoded_offset)
                .is_some_and(|slice| std::str::from_utf8(slice).is_ok())
            {
                return Err(CoreError::InvalidXml(
                    "ambiguous or unsupported decoded span boundary",
                ));
            }
            return Ok(node.start + decoded_offset);
        }
        let raw = std::str::from_utf8(&self.source[node.start..node.end])
            .map_err(|_| CoreError::UnsupportedEncoding("XML text is not UTF-8"))?;
        let mut raw_pos = 0usize;
        let mut decoded_pos = 0usize;
        while raw_pos < raw.len() {
            if decoded_pos == decoded_offset {
                return Ok(node.start + raw_pos);
            }
            let rest = &raw[raw_pos..];
            let ch = rest
                .chars()
                .next()
                .ok_or(CoreError::InvalidXml("invalid text boundary"))?;
            let (next_raw, decoded_len) = if ch == '&' {
                let (next, decoded) = decode_entity(raw, raw_pos)?;
                (next, decoded.len_utf8())
            } else {
                (raw_pos + ch.len_utf8(), ch.len_utf8())
            };
            if decoded_offset < decoded_pos + decoded_len {
                return Err(CoreError::InvalidXml(
                    "ambiguous or unsupported decoded span boundary",
                ));
            }
            raw_pos = next_raw;
            decoded_pos += decoded_len;
        }
        if decoded_pos == decoded_offset {
            Ok(node.end)
        } else {
            Err(CoreError::InvalidXml("decoded offset out of range"))
        }
    }
}

fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\r' | b'\n')
}

/// True for a legal XML 1.0 character.
#[must_use]
pub(crate) fn is_xml_char(ch: char) -> bool {
    let code = ch as u32;
    code == 0x9
        || code == 0xA
        || code == 0xD
        || (0x20..=0xD7FF).contains(&code)
        || (0xE000..=0xFFFD).contains(&code)
        || (0x10000..=0x10FFFF).contains(&code)
}

fn decode_entity(raw: &str, amp_pos: usize) -> Result<(usize, char), CoreError> {
    let rest = &raw[amp_pos..];
    let semicolon = rest
        .find(';')
        .ok_or(CoreError::InvalidXml("unterminated entity reference"))?;
    let body = &rest[1..semicolon];
    if body.is_empty() || body.contains('&') || body.contains('<') || body.len() > 32 {
        return Err(CoreError::InvalidXml("invalid entity reference"));
    }
    let ch = if let Some(hex) = body.strip_prefix("#x").or_else(|| body.strip_prefix("#X")) {
        if hex.is_empty() || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(CoreError::InvalidXml("invalid numeric entity"));
        }
        let code =
            u32::from_str_radix(hex, 16).map_err(|_| CoreError::InvalidXml("invalid entity"))?;
        char::from_u32(code).ok_or(CoreError::InvalidXml("invalid Unicode code point"))?
    } else if let Some(decimal) = body.strip_prefix('#') {
        if decimal.is_empty() || !decimal.bytes().all(|b| b.is_ascii_digit()) {
            return Err(CoreError::InvalidXml("invalid numeric entity"));
        }
        let code =
            u32::from_str_radix(decimal, 10).map_err(|_| CoreError::InvalidXml("invalid entity"))?;
        char::from_u32(code).ok_or(CoreError::InvalidXml("invalid Unicode code point"))?
    } else {
        match body {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => return Err(CoreError::InvalidXml("custom entity reference refused")),
        }
    };
    if !is_xml_char(ch) {
        return Err(CoreError::InvalidXml("entity expands to illegal XML character"));
    }
    Ok((amp_pos + semicolon + 1, ch))
}

fn decode_text(raw: &str) -> Result<String, CoreError> {
    let mut decoded = String::with_capacity(raw.len());
    let mut pos = 0usize;
    while pos < raw.len() {
        let rest = &raw[pos..];
        let ch = rest
            .chars()
            .next()
            .ok_or(CoreError::InvalidXml("invalid text boundary"))?;
        if ch == '&' {
            let (next, expanded) = decode_entity(raw, pos)?;
            decoded.push(expanded);
            pos = next;
        } else {
            if !is_xml_char(ch) {
                return Err(CoreError::InvalidXml("illegal XML character"));
            }
            decoded.push(ch);
            pos += ch.len_utf8();
        }
    }
    Ok(decoded)
}

struct Parser<'a> {
    source: &'a [u8],
    text: &'a str,
    pos: usize,
    document_start: usize,
    limits: &'a Limits,
    work: u64,
    nodes: usize,
    namespaces: NamespaceStack,
    elements: Vec<XmlElement>,
    texts: Vec<XmlText>,
    misc: Vec<XmlMisc>,
}

impl Parser<'_> {
    fn starts_with(&self, pattern: &[u8]) -> bool {
        self.source
            .get(self.pos..self.pos + pattern.len())
            .is_some_and(|slice| slice == pattern)
    }

    fn skip_whitespace(&mut self) {
        while self.pos < self.source.len() && is_space(self.source[self.pos]) {
            self.pos += 1;
        }
    }

    fn bump_node(&mut self) -> Result<(), CoreError> {
        let next = self.nodes as u64 + 1;
        if next > self.limits.max_xml_nodes as u64 {
            return Err(CoreError::Limit {
                counter: "xml_nodes",
                limit: self.limits.max_xml_nodes as u64,
                found: next,
            });
        }
        self.nodes += 1;
        self.work = self
            .work
            .checked_add(1)
            .ok_or(CoreError::Limit {
                counter: "xml_work_units",
                limit: self.limits.max_xml_work_units,
                found: u64::MAX,
            })?;
        if self.work > self.limits.max_xml_work_units {
            return Err(CoreError::Limit {
                counter: "xml_work_units",
                limit: self.limits.max_xml_work_units,
                found: self.work,
            });
        }
        Ok(())
    }

    fn parse_name(&mut self) -> Result<String, CoreError> {
        let start = self.pos;
        if self.pos >= self.source.len() {
            return Err(CoreError::InvalidXml("expected a name"));
        }
        while self.pos < self.source.len() {
            let byte = self.source[self.pos];
            if is_space(byte) || matches!(byte, b'/' | b'>' | b'=' | b'<') {
                break;
            }
            if byte < 0x80
                && !(byte.is_ascii_alphanumeric()
                    || matches!(byte, b'_' | b':' | b'-' | b'.'))
            {
                return Err(CoreError::InvalidXml("invalid name character"));
            }
            self.pos += 1;
        }
        if self.pos == start {
            return Err(CoreError::InvalidXml("empty name"));
        }
        let name = self
            .text
            .get(start..self.pos)
            .ok_or(CoreError::InvalidXml("name is not on a character boundary"))?;
        validate_qname(name)?;
        Ok(name.to_string())
    }

    fn parse_comment(&mut self) -> Result<(), CoreError> {
        let start = self.pos;
        if !self.starts_with(b"<!--") {
            return Err(CoreError::InvalidXml("expected comment"));
        }
        self.pos += 4;
        let rest = &self.text[self.pos..];
        let offset = rest
            .find("-->")
            .ok_or(CoreError::InvalidXml("unterminated comment"))?;
        let body = &rest[..offset];
        if body.contains("--") || body.ends_with('-') {
            return Err(CoreError::InvalidXml("invalid comment text"));
        }
        let value = body.to_string();
        self.pos += offset + 3;
        self.bump_node()?;
        self.misc.push(XmlMisc {
            start,
            end: self.pos,
            kind: MiscKind::Comment,
            value,
        });
        Ok(())
    }

    fn parse_processing_instruction(&mut self) -> Result<(), CoreError> {
        let start = self.pos;
        if !self.starts_with(b"<?") {
            return Err(CoreError::InvalidXml("expected processing instruction"));
        }
        self.pos += 2;
        let target_start = self.pos;
        while self.pos < self.source.len()
            && !is_space(self.source[self.pos])
            && !self.starts_with(b"?>")
        {
            self.pos += 1;
        }
        if self.pos == target_start {
            return Err(CoreError::InvalidXml("missing processing instruction target"));
        }
        let target = self.text[target_start..self.pos].to_string();
        validate_qname(&target)?;
        let rest = &self.text[self.pos..];
        let offset = rest
            .find("?>")
            .ok_or(CoreError::InvalidXml("unterminated processing instruction"))?;
        let body = rest[..offset].to_string();
        self.pos += offset + 2;
        if target.eq_ignore_ascii_case("xml") {
            if target != "xml" {
                return Err(CoreError::InvalidXml("reserved processing instruction target"));
            }
            if start != self.document_start {
                return Err(CoreError::InvalidXml(
                    "XML declaration is only allowed at the start of the document",
                ));
            }
            if let Some(encoding) = find_pseudo_attribute(&body, "encoding") {
                if !encoding.eq_ignore_ascii_case("utf-8") && !encoding.eq_ignore_ascii_case("utf8")
                {
                    return Err(CoreError::UnsupportedEncoding(
                        "only UTF-8 XML declarations are supported",
                    ));
                }
            }
        }
        self.bump_node()?;
        self.misc.push(XmlMisc {
            start,
            end: self.pos,
            kind: MiscKind::ProcessingInstruction,
            value: if target == "xml" {
                format!("xml{body}")
            } else {
                format!("{target}{body}")
            },
        });
        Ok(())
    }

    fn parse_element(&mut self, parent: Option<usize>) -> Result<usize, CoreError> {
        let start = self.pos;
        if !self.starts_with(b"<") {
            return Err(CoreError::InvalidXml("expected start tag"));
        }
        self.pos += 1;
        let raw_name = self.parse_name()?;
        let (prefix_ref, local_ref) = validate_qname(&raw_name)?;
        let prefix = prefix_ref.map(str::to_string);
        let local = local_ref.to_string();

        let mut attributes: Vec<XmlAttribute> = Vec::new();
        let mut declarations: Vec<(Option<String>, String)> = Vec::new();
        let self_closing: bool;
        loop {
            let before_ws = self.pos;
            self.skip_whitespace();
            let had_ws = self.pos > before_ws;
            if self.pos >= self.source.len() {
                return Err(CoreError::InvalidXml("unterminated start tag"));
            }
            let byte = self.source[self.pos];
            if byte == b'>' {
                self.pos += 1;
                self_closing = false;
                break;
            }
            if byte == b'/' {
                self.pos += 1;
                if self.pos >= self.source.len() || self.source[self.pos] != b'>' {
                    return Err(CoreError::InvalidXml("malformed empty-element tag"));
                }
                self.pos += 1;
                self_closing = true;
                break;
            }
            if !had_ws {
                return Err(CoreError::InvalidXml(
                    "whitespace required before attribute",
                ));
            }
            let attr_name = self.parse_name()?;
            self.skip_whitespace();
            if self.pos >= self.source.len() || self.source[self.pos] != b'=' {
                return Err(CoreError::InvalidXml("missing '=' after attribute name"));
            }
            self.pos += 1;
            self.skip_whitespace();
            if self.pos >= self.source.len() {
                return Err(CoreError::InvalidXml("missing attribute value"));
            }
            let quote = self.source[self.pos];
            if quote != b'"' && quote != b'\'' {
                return Err(CoreError::InvalidXml("attribute value must be quoted"));
            }
            self.pos += 1;
            let value_start = self.pos;
            while self.pos < self.source.len() && self.source[self.pos] != quote {
                if self.source[self.pos] == b'<' {
                    return Err(CoreError::InvalidXml("raw '<' inside attribute value"));
                }
                self.pos += 1;
            }
            if self.pos >= self.source.len() {
                return Err(CoreError::InvalidXml("unterminated attribute value"));
            }
            let value_end = self.pos;
            self.pos += 1;
            let raw_value = &self.text[value_start..value_end];
            let value = decode_text(raw_value)?;

            let found = attributes.len() as u64 + 1;
            if found > self.limits.max_xml_attributes as u64 {
                return Err(CoreError::Limit {
                    counter: "xml_attributes",
                    limit: self.limits.max_xml_attributes as u64,
                    found,
                });
            }
            if attributes
                .iter()
                .any(|existing| existing.raw_name == attr_name)
            {
                return Err(CoreError::InvalidXml("duplicate attribute name"));
            }
            let (attr_prefix_ref, attr_local_ref) = validate_qname(&attr_name)?;
            let is_namespace_decl = attr_name == "xmlns" || attr_prefix_ref == Some("xmlns");
            let attr_prefix = attr_prefix_ref.map(str::to_string);
            let attr_local = attr_local_ref.to_string();
            if is_namespace_decl {
                let declared_prefix = if attr_name == "xmlns" {
                    None
                } else {
                    Some(attr_local.clone())
                };
                declarations.push((declared_prefix, value.clone()));
            }
            attributes.push(XmlAttribute {
                raw_name: attr_name,
                prefix: attr_prefix,
                local: attr_local,
                namespace_uri: if is_namespace_decl {
                    Some(XMLNS_NAMESPACE.to_string())
                } else {
                    None
                },
                raw_value_start: value_start,
                raw_value_end: value_end,
                value,
                is_namespace_decl,
            });
        }

        self.namespaces.push(&declarations)?;
        let element_namespace = self.namespaces.resolve_element(prefix.as_deref())?;
        let mut expanded: Vec<(Option<String>, String)> = Vec::new();
        for attribute in &mut attributes {
            if attribute.is_namespace_decl {
                continue;
            }
            let uri = self.namespaces.resolve_attribute(attribute.prefix.as_deref())?;
            let key = (uri.clone(), attribute.local.clone());
            if expanded.contains(&key) {
                return Err(CoreError::InvalidXml(
                    "duplicate attribute expanded name",
                ));
            }
            expanded.push(key);
            attribute.namespace_uri = uri;
        }

        let depth = match parent {
            Some(parent_index) => {
                let parent_depth = self
                    .elements
                    .get(parent_index)
                    .map(|element| element.depth)
                    .ok_or(CoreError::InvalidXml("unknown parent element"))?;
                parent_depth + 1
            }
            None => 1,
        };
        if depth as u64 > self.limits.max_xml_depth as u64 {
            return Err(CoreError::Limit {
                counter: "xml_depth",
                limit: self.limits.max_xml_depth as u64,
                found: depth as u64,
            });
        }
        self.bump_node()?;

        let index = self.elements.len();
        self.elements.push(XmlElement {
            index,
            parent,
            depth,
            raw_name: raw_name.clone(),
            prefix,
            local,
            namespace_uri: element_namespace,
            start,
            open_end: self.pos,
            close_start: None,
            end: self.pos,
            self_closing,
            attributes,
            children: Vec::new(),
            text_nodes: Vec::new(),
        });

        if self_closing {
            self.elements[index].open_end = self.pos;
            self.elements[index].end = self.pos;
            self.namespaces.pop()?;
            return Ok(index);
        }

        loop {
            if self.pos >= self.source.len() {
                return Err(CoreError::InvalidXml("unterminated element"));
            }
            if self.source[self.pos] != b'<' {
                let text_start = self.pos;
                while self.pos < self.source.len() && self.source[self.pos] != b'<' {
                    self.pos += 1;
                }
                let raw = &self.text[text_start..self.pos];
                if raw.contains("]]>") {
                    return Err(CoreError::InvalidXml("']]>' not allowed in text"));
                }
                let has_text = !raw.is_empty();
                let value = decode_text(raw)?;
                if has_text {
                    self.bump_node()?;
                    let text_index = self.texts.len();
                    self.texts.push(XmlText {
                        index: text_index,
                        parent: index,
                        kind: TextKind::Text,
                        start: text_start,
                        end: self.pos,
                        value,
                    });
                    self.elements[index].text_nodes.push(text_index);
                }
                continue;
            }
            if self.starts_with(b"</") {
                let close_start = self.pos;
                self.pos += 2;
                let close_name = self.parse_name()?;
                self.skip_whitespace();
                if self.pos >= self.source.len() || self.source[self.pos] != b'>' {
                    return Err(CoreError::InvalidXml("malformed end tag"));
                }
                self.pos += 1;
                if close_name != raw_name {
                    return Err(CoreError::InvalidXml("mismatched end tag"));
                }
                self.namespaces.pop()?;
                let end = self.pos;
                let element = &mut self.elements[index];
                element.close_start = Some(close_start);
                element.end = end;
                return Ok(index);
            }
            if self.starts_with(b"<!--") {
                self.parse_comment()?;
                continue;
            }
            if self.starts_with(b"<![CDATA[") {
                self.pos += 9;
                let rest = &self.text[self.pos..];
                let offset = rest
                    .find("]]>")
                    .ok_or(CoreError::InvalidXml("unterminated CDATA section"))?;
                let content_start = self.pos;
                let content_end = self.pos + offset;
                let value = self.text[content_start..content_end].to_string();
                self.pos = content_end + 3;
                self.bump_node()?;
                let text_index = self.texts.len();
                self.texts.push(XmlText {
                    index: text_index,
                    parent: index,
                    kind: TextKind::CData,
                    start: content_start,
                    end: content_end,
                    value,
                });
                self.elements[index].text_nodes.push(text_index);
                continue;
            }
            if self.starts_with(b"<?") {
                self.parse_processing_instruction()?;
                continue;
            }
            if self.starts_with(b"<!") {
                return Err(CoreError::InvalidXml(
                    "DTDs and markup declarations are not allowed",
                ));
            }
            let child = self.parse_element(Some(index))?;
            self.elements[index].children.push(child);
        }
    }
}

fn find_pseudo_attribute(body: &str, name: &str) -> Option<String> {
    let bytes = body.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index..].starts_with(name.as_bytes()) {
            let mut cursor = index + name.len();
            while cursor < bytes.len() && is_space(bytes[cursor]) {
                cursor += 1;
            }
            if cursor < bytes.len() && bytes[cursor] == b'=' {
                cursor += 1;
                while cursor < bytes.len() && is_space(bytes[cursor]) {
                    cursor += 1;
                }
                if cursor < bytes.len() && (bytes[cursor] == b'"' || bytes[cursor] == b'\'') {
                    let quote = bytes[cursor];
                    cursor += 1;
                    let start = cursor;
                    while cursor < bytes.len() && bytes[cursor] != quote {
                        cursor += 1;
                    }
                    if cursor <= bytes.len() {
                        return Some(body[start..cursor].to_string());
                    }
                }
            }
        }
        index += 1;
    }
    None
}
