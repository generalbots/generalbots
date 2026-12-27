//! BIFF12 record primitives shared by the `.xlsb` scanners.
//!
//! A BIFF12 stream is a sequence of `[varint type][varint length][body]`
//! records (MS-XLSB 2.1.4). These helpers read them without copying bodies and
//! decode the three scalar shapes the layout scanner needs.

/// Walks BIFF12 records without buffering them: the header is a 7-bit varint
/// type followed by a 7-bit varint byte length (MS-XLSB 2.1.4).
pub struct Records<'a> {
    data: &'a [u8],
    position: usize,
}

impl Records<'_> {
    pub fn has_unread_bytes(&self) -> bool {
        self.position < self.data.len()
    }
}

impl<'a> Iterator for Records<'a> {
    type Item = (u16, &'a [u8]);

    fn next(&mut self) -> Option<Self::Item> {
        let (kind, after_type) = read_varint(self.data, self.position, 2)?;
        let (length, after_length) = read_varint(self.data, after_type, 4)?;
        let end = after_length.checked_add(length)?;
        let payload = self.data.get(after_length..end)?;
        self.position = end;
        Some((kind as u16, payload))
    }
}

pub fn records(data: &[u8]) -> Records<'_> {
    Records { data, position: 0 }
}

/// Reads a BIFF12 varint of at most `max_bytes` bytes.
fn read_varint(data: &[u8], start: usize, max_bytes: usize) -> Option<(usize, usize)> {
    let mut value = 0usize;
    let mut position = start;
    for index in 0..max_bytes {
        let byte = *data.get(position)?;
        position += 1;
        value |= usize::from(byte & 0x7F) << (7 * index);
        if byte & 0x80 == 0 {
            return Some((value, position));
        }
    }
    None
}

pub fn read_u16(data: &[u8], offset: usize) -> Option<u16> {
    let bytes = data.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_le_bytes([bytes[0], bytes[1]]))
}

pub fn read_u32(data: &[u8], offset: usize) -> Option<u32> {
    let bytes = data.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// An `XLWideString`: a 4-byte character count followed by UTF-16LE units.
/// A count of `0xFFFF_FFFF` is the null string.
pub fn wide_string(data: &[u8], offset: usize) -> Option<(String, usize)> {
    let count = read_u32(data, offset)?;
    if count == 0xFFFF_FFFF {
        return Some((String::new(), offset + 4));
    }
    let length = usize::try_from(count).ok()?.checked_mul(2)?;
    let start = offset.checked_add(4)?;
    let bytes = data.get(start..start.checked_add(length)?)?;
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    Some((String::from_utf16_lossy(&units), start + length))
}

/// Resolve workbook sheet names to internal worksheet parts in tab order.
/// Never treat an external target or a chart sheet as worksheet metadata.
pub fn worksheets(workbook: &[u8], rels: &[u8]) -> Vec<(String, String)> {
    use crate::{Limits, Relationships, XmlSourceMap};
    use std::collections::HashMap;

    let mut sheets = Vec::new();
    let limits = Limits {
        max_xml_nodes: 16_384,
        ..Limits::default()
    };
    let Ok(map) = XmlSourceMap::parse(rels, &limits) else {
        return sheets;
    };
    let Ok(relationships) = Relationships::parse_for_owner("xl/workbook.bin", &map) else {
        return sheets;
    };
    let mut targets: HashMap<_, _> = relationships
        .edges()
        .iter()
        .filter(|rel| rel.rel_type.ends_with("/worksheet"))
        .filter_map(|rel| Some((rel.id.as_str(), rel.resolved_part.as_ref()?)))
        .collect();
    for (kind, payload) in records(workbook) {
        if kind == 0x0090 {
            break;
        } // BrtEndBundleShs
        if kind != 0x009c {
            continue;
        } // BrtBundleSh
        let Some((id, offset)) = wide_string(payload, 8) else {
            continue;
        };
        let Some((name, _)) = wide_string(payload, offset) else {
            continue;
        };
        if let Some(target) = targets.remove(id.as_str()) {
            sheets.push((name, target.to_owned()));
        }
    }
    sheets
}
