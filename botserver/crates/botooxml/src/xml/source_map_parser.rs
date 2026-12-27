//! Streaming XML parser for the lossless source map.

use super::decode::{decode_text, find_pseudo_attribute};
use super::{is_space, MiscKind, TextKind, XmlAttribute, XmlElement, XmlMisc, XmlText};
use crate::error::CoreError;
use crate::limits::Limits;
use crate::xml::namespaces::{validate_qname, NamespaceStack, XMLNS_NAMESPACE};

pub(super) struct Parser<'a> {
    pub(super) source: &'a [u8],
    pub(super) text: &'a str,
    pub(super) pos: usize,
    pub(super) document_start: usize,
    pub(super) limits: &'a Limits,
    pub(super) work: u64,
    pub(super) nodes: usize,
    pub(super) namespaces: NamespaceStack,
    pub(super) elements: Vec<XmlElement>,
    pub(super) texts: Vec<XmlText>,
    pub(super) misc: Vec<XmlMisc>,
}

impl Parser<'_> {
    pub(super) fn starts_with(&self, pattern: &[u8]) -> bool {
        self.source
            .get(self.pos..self.pos + pattern.len())
            .is_some_and(|slice| slice == pattern)
    }

    pub(super) fn skip_whitespace(&mut self) {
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

    pub(super) fn parse_comment(&mut self) -> Result<(), CoreError> {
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

    pub(super) fn parse_processing_instruction(&mut self) -> Result<(), CoreError> {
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

    pub(super) fn parse_element(&mut self, parent: Option<usize>) -> Result<usize, CoreError> {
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
