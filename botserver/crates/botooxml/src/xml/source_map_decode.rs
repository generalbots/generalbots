//! XML entity decoding and XML-declaration pseudo-attribute lookup.

use super::{is_space, is_xml_char};
use crate::error::CoreError;

pub(super) fn decode_entity(raw: &str, amp_pos: usize) -> Result<(usize, char), CoreError> {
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

pub(super) fn decode_text(raw: &str) -> Result<String, CoreError> {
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

pub(super) fn find_pseudo_attribute(body: &str, name: &str) -> Option<String> {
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
