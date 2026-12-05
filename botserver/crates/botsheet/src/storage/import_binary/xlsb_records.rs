//! BIFF12 record primitives shared by the `.xlsb` scanners.
//!
//! A BIFF12 stream is a sequence of `[varint type][varint length][body]`
//! records (MS-XLSB 2.1.4). These helpers read them without copying bodies and
//! decode the three scalar shapes the layout scanner needs.

/// Walks BIFF12 records without buffering them: the header is a 7-bit varint
/// type followed by a 7-bit varint byte length (MS-XLSB 2.1.4).
pub(super) struct Records<'a> {
    data: &'a [u8],
    position: usize,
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

pub(super) fn records(data: &[u8]) -> Records<'_> {
    Records { data, position: 0 }
}

/// Reads a BIFF12 varint of at most `max_bytes` bytes.
pub(super) fn read_varint(data: &[u8], start: usize, max_bytes: usize) -> Option<(usize, usize)> {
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

pub(super) fn read_u16(data: &[u8], offset: usize) -> Option<u16> {
    let bytes = data.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_le_bytes([bytes[0], bytes[1]]))
}

pub(super) fn read_u32(data: &[u8], offset: usize) -> Option<u32> {
    let bytes = data.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// An `XLWideString`: a 4-byte character count followed by UTF-16LE units.
/// A count of `0xFFFF_FFFF` is the null string.
pub(super) fn wide_string(data: &[u8], offset: usize) -> Option<(String, usize)> {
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

/// Test-only BIFF12 record encoder, shared with the layout tests.
#[cfg(test)]
pub(super) fn record(kind: u16, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    if kind > 0x7F {
        out.push(0x80 | (kind & 0x7F) as u8);
        out.push((kind >> 7) as u8);
    } else {
        out.push(kind as u8);
    }
    let mut length = payload.len();
    loop {
        let mut byte = (length & 0x7F) as u8;
        length >>= 7;
        if length > 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if length == 0 {
            break;
        }
    }
    out.extend_from_slice(payload);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_round_trip_through_the_varint_header() {
        let mut body = record(0x0000, &[1, 0, 0, 0]);
        body.extend(record(0x00B0, &[0u8; 16]));
        let mut parsed = records(&body);
        let first = parsed.next().unwrap_or((0, &[]));
        assert_eq!(first.0, 0x0000, "BrtRowHdr");
        assert_eq!(first.1.len(), 4);
        assert_eq!(
            parsed.next().map(|next| next.0),
            Some(0x00B0),
            "BrtMergeCell"
        );
        assert!(parsed.next().is_none());
    }

    #[test]
    fn a_truncated_record_stops_the_walk_instead_of_panicking() {
        let mut body = record(0x0000, &[1, 0, 0, 0]);
        body.extend([0x00, 0x20]); // length 32, but no body follows
        assert_eq!(
            records(&body).count(),
            1,
            "the incomplete record is skipped"
        );
    }
}
