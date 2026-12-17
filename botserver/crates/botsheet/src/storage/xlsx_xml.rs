//! Namespace-aware XML tag scanner for the XLSX preserve path (#4249).
//!
//! OOXML prefixes carry no identity beyond the namespace URI. This scanner
//! resolves element and attribute names against the namespace declarations in
//! scope while retaining byte spans, so callers can patch the original XML
//! without re-serializing the whole document or stripping prefixes.

use std::collections::HashMap;

pub(crate) const SPREADSHEET_MAIN_NS: &str =
    "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
pub(crate) const SPREADSHEET_STRICT_NS: &str = "http://purl.oclc.org/ooxml/spreadsheetml/main";
pub(crate) const RELATIONSHIP_NS: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
pub(crate) const RELATIONSHIP_STRICT_NS: &str =
    "http://purl.oclc.org/ooxml/officeDocument/relationships";
pub(crate) const PACKAGE_REL_NS: &str =
    "http://schemas.openxmlformats.org/package/2006/relationships";

#[derive(Debug, Clone)]
pub(crate) struct XmlAttr {
    pub name: String,
    pub prefix: String,
    pub local: String,
    pub ns: Option<String>,
    pub value: String,
    pub start: usize,
    pub end: usize,
    pub value_start: usize,
    pub value_end: usize,
}

#[derive(Debug, Clone)]
pub(crate) struct XmlTag {
    pub start: usize,
    pub end: usize,
    pub qname: String,
    pub prefix: String,
    pub local: String,
    pub ns: Option<String>,
    pub attrs: Vec<XmlAttr>,
    pub self_closing: bool,
    pub closing: bool,
}

impl XmlTag {
    pub(crate) fn prefix_sep(&self) -> &'static str {
        if self.prefix.is_empty() {
            ""
        } else {
            ":"
        }
    }
}

pub(crate) struct XmlScanner<'a> {
    xml: &'a str,
    cursor: usize,
    scopes: Vec<HashMap<String, String>>,
}

impl<'a> XmlScanner<'a> {
    pub(crate) fn new(xml: &'a str) -> Self {
        let mut root = HashMap::new();
        root.insert("xml".to_string(), "http://www.w3.org/XML/1998/namespace".to_string());
        Self {
            xml,
            cursor: 0,
            scopes: vec![root],
        }
    }

    pub(crate) fn next_tag(&mut self) -> Result<Option<XmlTag>, String> {
        loop {
            let Some(offset) = self.xml[self.cursor..].find('<') else {
                self.cursor = self.xml.len();
                return Ok(None);
            };
            let start = self.cursor + offset;
            let rest = &self.xml[start..];
            if rest.starts_with("<!--") {
                let close = rest
                    .find("-->")
                    .ok_or_else(|| "unterminated XML comment".to_string())?;
                self.cursor = start + close + 3;
                continue;
            }
            if rest.starts_with("<![CDATA[") {
                let close = rest
                    .find("]]>")
                    .ok_or_else(|| "unterminated CDATA section".to_string())?;
                self.cursor = start + close + 3;
                continue;
            }
            if rest.starts_with("<?") {
                let close = rest
                    .find("?>")
                    .ok_or_else(|| "unterminated XML processing instruction".to_string())?;
                self.cursor = start + close + 2;
                continue;
            }
            if rest.starts_with("<!") {
                let end = plain_tag_end(rest)?;
                self.cursor = start + end + 1;
                continue;
            }
            return self.parse_tag(start).map(Some);
        }
    }

    fn parse_tag(&mut self, start: usize) -> Result<XmlTag, String> {
        let bytes = self.xml.as_bytes();
        let len = bytes.len();
        let mut index = start + 1;
        let closing = bytes.get(index) == Some(&b'/');
        if closing {
            index += 1;
        }
        while index < len && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        let name_start = index;
        while index < len {
            let byte = bytes[index];
            if byte.is_ascii_whitespace() || byte == b'>' || byte == b'/' {
                break;
            }
            index += 1;
        }
        if index == name_start {
            return Err("empty XML tag name".to_string());
        }
        let qname = self.xml[name_start..index].to_string();
        let (prefix, local) = split_qname(&qname);

        struct RawAttr {
            name: String,
            prefix: String,
            local: String,
            value: String,
            start: usize,
            end: usize,
            value_start: usize,
            value_end: usize,
        }
        let mut raw_attrs = Vec::new();
        let mut self_closing = false;
        let end;
        loop {
            while index < len && bytes[index].is_ascii_whitespace() {
                index += 1;
            }
            if index >= len {
                return Err(format!("unterminated XML tag <{qname}>"));
            }
            if bytes[index] == b'>' {
                end = index + 1;
                break;
            }
            if bytes[index] == b'/' {
                if bytes.get(index + 1) == Some(&b'>') {
                    self_closing = true;
                    end = index + 2;
                    break;
                }
                return Err(format!("malformed XML tag <{qname}>"));
            }
            let attr_start = index;
            while index < len {
                let byte = bytes[index];
                if byte.is_ascii_whitespace()
                    || byte == b'='
                    || byte == b'>'
                    || byte == b'/'
                {
                    break;
                }
                index += 1;
            }
            let attr_name = self.xml[attr_start..index].to_string();
            if attr_name.is_empty() {
                return Err(format!("malformed attribute in <{qname}>"));
            }
            while index < len && bytes[index].is_ascii_whitespace() {
                index += 1;
            }
            if bytes.get(index) != Some(&b'=') {
                return Err(format!("attribute {attr_name} in <{qname}> has no value"));
            }
            index += 1;
            while index < len && bytes[index].is_ascii_whitespace() {
                index += 1;
            }
            let quote = *bytes
                .get(index)
                .ok_or_else(|| format!("attribute {attr_name} in <{qname}> has no quote"))?;
            if quote != b'"' && quote != b'\'' {
                return Err(format!("attribute {attr_name} in <{qname}> is unquoted"));
            }
            index += 1;
            let value_start = index;
            while index < len && bytes[index] != quote {
                index += 1;
            }
            if index >= len {
                return Err(format!("unterminated attribute {attr_name} in <{qname}>"));
            }
            let value_end = index;
            index += 1;
            let attr_end = index;
            let raw_value = &self.xml[value_start..value_end];
            let (attr_prefix, attr_local) = split_qname(&attr_name);
            raw_attrs.push(RawAttr {
                name: attr_name,
                prefix: attr_prefix,
                local: attr_local,
                value: xml_unescape(raw_value),
                start: attr_start,
                end: attr_end,
                value_start,
                value_end,
            });
        }

        let mut next_scope = self
            .scopes
            .last()
            .cloned()
            .unwrap_or_default();
        if !closing {
            for attr in &raw_attrs {
                if attr.name == "xmlns" {
                    next_scope.insert(String::new(), attr.value.clone());
                } else if attr.prefix == "xmlns" {
                    next_scope.insert(attr.local.clone(), attr.value.clone());
                }
            }
        }
        let active_scope = if closing {
            self.scopes.last().cloned().unwrap_or_default()
        } else {
            next_scope.clone()
        };
        let ns = resolve_element_ns(&prefix, &active_scope);
        let attrs = raw_attrs
            .into_iter()
            .map(|attr| {
                let attr_ns = if attr.prefix.is_empty()
                    || attr.name == "xmlns"
                    || attr.prefix == "xmlns"
                {
                    None
                } else {
                    active_scope.get(&attr.prefix).cloned()
                };
                XmlAttr {
                    name: attr.name,
                    prefix: attr.prefix,
                    local: attr.local,
                    ns: attr_ns,
                    value: attr.value,
                    start: attr.start,
                    end: attr.end,
                    value_start: attr.value_start,
                    value_end: attr.value_end,
                }
            })
            .collect();

        if closing {
            if self.scopes.len() > 1 {
                self.scopes.pop();
            }
        } else if !self_closing {
            self.scopes.push(next_scope);
        }
        self.cursor = end;
        Ok(XmlTag {
            start,
            end,
            qname,
            prefix,
            local,
            ns,
            attrs,
            self_closing,
            closing,
        })
    }
}

fn plain_tag_end(rest: &str) -> Result<usize, String> {
    let bytes = rest.as_bytes();
    let mut quote = None;
    let mut index = 1usize;
    while index < bytes.len() {
        let byte = bytes[index];
        match quote {
            Some(open) if byte == open => quote = None,
            Some(_) => {}
            None if byte == b'"' || byte == b'\'' => quote = Some(byte),
            None if byte == b'>' => return Ok(index),
            None => {}
        }
        index += 1;
    }
    Err("unterminated XML declaration".to_string())
}

fn split_qname(name: &str) -> (String, String) {
    match name.split_once(':') {
        Some((prefix, local)) => (prefix.to_string(), local.to_string()),
        None => (String::new(), name.to_string()),
    }
}

fn resolve_element_ns(prefix: &str, scope: &HashMap<String, String>) -> Option<String> {
    if prefix.is_empty() {
        // No declaration at all means the caller scanned a fragment without its
        // ancestor namespaces; an explicit `xmlns=""` resolves to `Some("")` so
        // it is not mistaken for the spreadsheet namespace.
        scope.get("").cloned()
    } else {
        scope.get(prefix).cloned()
    }
}

pub(crate) fn is_spreadsheet_ns(ns: Option<&str>) -> bool {
    matches!(
        ns,
        None | Some(SPREADSHEET_MAIN_NS) | Some(SPREADSHEET_STRICT_NS)
    )
}

pub(crate) fn is_spreadsheet_tag(tag: &XmlTag, local: &str) -> bool {
    !tag.closing && tag.local == local && is_spreadsheet_ns(tag.ns.as_deref())
}

pub(crate) fn is_package_relationship_ns(ns: Option<&str>) -> bool {
    matches!(ns, None | Some(PACKAGE_REL_NS))
}

pub(crate) fn is_package_relationship_tag(tag: &XmlTag, local: &str) -> bool {
    !tag.closing
        && tag.local == local
        && is_package_relationship_ns(tag.ns.as_deref())
}

pub(crate) fn is_relationship_ns(ns: Option<&str>) -> bool {
    matches!(
        ns,
        Some(RELATIONSHIP_NS) | Some(RELATIONSHIP_STRICT_NS)
    )
}

pub(crate) fn plain_attr<'a>(tag: &'a XmlTag, local: &str) -> Option<&'a str> {
    tag.attrs
        .iter()
        .find(|attr| attr.ns.is_none() && attr.local == local)
        .map(|attr| attr.value.as_str())
}

pub(crate) fn relationship_attr<'a>(tag: &'a XmlTag, local: &str) -> Option<&'a str> {
    tag.attrs
        .iter()
        .find(|attr| is_relationship_ns(attr.ns.as_deref()) && attr.local == local)
        .or_else(|| {
            tag.attrs
                .iter()
                .find(|attr| attr.prefix.is_empty() && attr.local == local)
        })
        .map(|attr| attr.value.as_str())
}

pub(crate) fn attr_by_local<'a>(tag: &'a XmlTag, local: &str) -> Option<&'a XmlAttr> {
    tag.attrs.iter().find(|attr| attr.local == local)
}

/// Escapes text for an XML element body or attribute; quotes only need escaping
/// in attributes.
pub(crate) fn xml_escape(s: &str, quote: bool) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if quote => out.push_str("&quot;"),
            '\'' if quote => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

/// Decodes the named and numeric XML references found in OOXML attributes and
/// formula/value text.
pub(crate) fn xml_unescape(s: &str) -> String {
    let named = s
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&");
    decode_numeric_references(&named)
}

fn decode_numeric_references(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find("&#") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find(';') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let body = &after[..end];
        let decoded = if let Some(hex) = body.strip_prefix(['x', 'X']) {
            u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
        } else {
            body.parse::<u32>().ok().and_then(char::from_u32)
        };
        match decoded {
            Some(character) => out.push(character),
            None => out.push_str(&rest[start..start + 2 + end + 1]),
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

/// Resolves a relationship target against a base package directory.
pub(crate) fn resolve_package_target(base_dir: &str, target: &str) -> Option<String> {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut parts: Vec<&str> = if let Some(rest) = trimmed.strip_prefix('/') {
        rest.split('/').filter(|part| !part.is_empty()).collect()
    } else {
        base_dir
            .split('/')
            .filter(|part| !part.is_empty())
            .collect()
    };
    if trimmed.starts_with('/') && parts.is_empty() {
        return None;
    }
    for component in trimmed.split('/') {
        match component {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}
