//! Shared XML helpers for worksheet layout/cell emission.
//!
//! The namespace-aware cell builder lives in `xlsx_cell_build`; these helpers
//! retain the byte-offset utilities used by the layout patcher and tests.

/// Byte offset of the `>` that closes the tag starting at `start`.
pub(super) fn tag_end(xml: &str, start: usize) -> Result<usize, String> {
    let bytes = xml.as_bytes();
    let mut quote: Option<u8> = None;
    let mut index = start;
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
    Err("worksheet XML has an unterminated tag".to_string())
}

/// True when `rest` starts with `<name` followed by an attribute boundary.
pub(super) fn starts_tag(rest: &str, name: &str) -> bool {
    let Some(tail) = rest.strip_prefix('<') else {
        return false;
    };
    let Some(after) = tail.strip_prefix(name) else {
        return false;
    };
    after
        .chars()
        .next()
        .map_or(true, |c| c.is_ascii_whitespace() || c == '>' || c == '/')
}

/// Parses `name="value"` pairs of an opening tag, preserving document order.
pub(super) fn parse_attributes(opening: &str) -> Vec<(&str, &str)> {
    let bytes = opening.as_bytes();
    let mut out = Vec::new();
    let mut index = 1usize;
    while index < bytes.len() && !bytes[index].is_ascii_whitespace() && bytes[index] != b'>' {
        index += 1;
    }
    while index < bytes.len() {
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= bytes.len() || bytes[index] == b'>' || bytes[index] == b'/' {
            break;
        }
        let name_start = index;
        while index < bytes.len()
            && bytes[index] != b'='
            && !bytes[index].is_ascii_whitespace()
            && bytes[index] != b'>'
        {
            index += 1;
        }
        let name = &opening[name_start..index];
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index < bytes.len() && bytes[index] == b'=' {
            index += 1;
        }
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        let value = if index < bytes.len() && (bytes[index] == b'"' || bytes[index] == b'\'') {
            let quote = bytes[index];
            index += 1;
            let value_start = index;
            while index < bytes.len() && bytes[index] != quote {
                index += 1;
            }
            let value = &opening[value_start..index.min(opening.len())];
            if index < bytes.len() {
                index += 1;
            }
            value
        } else {
            let value_start = index;
            while index < bytes.len() && !bytes[index].is_ascii_whitespace() && bytes[index] != b'>'
            {
                index += 1;
            }
            &opening[value_start..index]
        };
        if !name.is_empty() {
            out.push((name, value));
        }
    }
    out
}

/// Reads the value of `name` from an opening tag.
pub(super) fn attribute<'a>(opening: &'a str, name: &str) -> Option<&'a str> {
    parse_attributes(opening)
        .into_iter()
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value)
}

/// Escapes the entities an XML text node/attribute needs.
pub(super) fn xml_escape(s: &str) -> String {
    super::xlsx_xml::xml_escape(s, true)
}

/// Decodes named and numeric XML character references.
pub(super) fn xml_unescape(s: &str) -> String {
    super::xlsx_xml::xml_unescape(s)
}

/// Parses a `"row,col"` model key (0-based, the grid's convention).
pub(super) fn parse_cell_key(key: &str) -> Result<(u32, u32), String> {
    let (row, col) = key
        .split_once(',')
        .ok_or_else(|| format!("bad cell key {key}"))?;
    let row = row
        .parse::<u32>()
        .map_err(|_| format!("bad row in {key}"))?;
    let col = col
        .parse::<u32>()
        .map_err(|_| format!("bad col in {key}"))?;
    Ok((row, col))
}
