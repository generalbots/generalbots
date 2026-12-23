//! Lossless, byte-exact XML source map.
//!
//! The parser records every element, attribute, text node, CDATA section,
//! comment and processing instruction with exact raw byte spans, while also
//! exposing decoded values and resolved namespaces. It is intentionally small
//! and strict: UTF-8 only (optional BOM preserved), no DTDs or custom entities,
//! no external references, and every prefix must be declared.

use crate::error::CoreError;
use crate::limits::Limits;
use crate::xml::namespaces::NamespaceStack;

#[path = "source_map_decode.rs"]
mod decode;
#[path = "source_map_parser.rs"]
mod parser;

use self::decode::decode_entity;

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
        let mut parser = parser::Parser {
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
