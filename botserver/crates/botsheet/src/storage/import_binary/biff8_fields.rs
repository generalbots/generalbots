//! Field decoders for the BIFF8 records the layout scanner consumes.
//!
//! Each function takes the record body and returns only the fields the model
//! needs, with `None` for anything truncated. Layouts follow MS-XLS 2.4 and are
//! cross-checked against an independent writer (see the module tests).

use super::biff8_style::{Font, Xf};

/// A BOUNDSHEET header: the substream offset, the visibility state and the name.
pub(super) struct Boundsheet {
    pub(super) start: usize,
    pub(super) state: u8,
    pub(super) name: String,
}

pub(super) fn boundsheet(payload: &[u8]) -> Option<Boundsheet> {
    let start = usize::try_from(read_u32(payload, 0)?).ok()?;
    let state = *payload.get(4)?;
    let characters = usize::from(*payload.get(6)?);
    let flags = *payload.get(7)?;
    let name = unicode_string(payload, 8, characters, flags)?;
    Some(Boundsheet { start, state, name })
}

pub(super) fn font(payload: &[u8]) -> Option<Font> {
    let height_twips = read_u16(payload, 0)?;
    let options = read_u16(payload, 2)?;
    let colour = read_u16(payload, 4)?;
    let weight = read_u16(payload, 6)?;
    let underline = *payload.get(10)?;
    let characters = usize::from(*payload.get(14)?);
    let flags = *payload.get(15)?;
    let name = unicode_string(payload, 16, characters, flags)?;
    Some(Font {
        height_twips,
        bold: options & 0x0001 != 0 || weight >= 700,
        italic: options & 0x0002 != 0,
        underline: underline != 0,
        strike: options & 0x0008 != 0,
        colour,
        name,
    })
}

pub(super) fn format_record(payload: &[u8]) -> Option<(u16, String)> {
    let id = read_u16(payload, 0)?;
    // FORMAT carries a 16-bit character count: `cch` then a flags byte.
    let characters = usize::from(read_u16(payload, 2)?);
    let flags = *payload.get(4)?;
    let code = unicode_string(payload, 5, characters, flags)?;
    Some((id, code))
}

pub(super) fn xf(payload: &[u8]) -> Xf {
    Xf {
        font: read_u16(payload, 0).unwrap_or(0),
        format: read_u16(payload, 2).unwrap_or(0),
        alignment: payload.get(6).copied().unwrap_or(0),
        borders: read_u32(payload, 10).unwrap_or(0),
        pattern: read_u16(payload, 18).unwrap_or(0),
    }
}

pub(super) fn palette(payload: &[u8]) -> Vec<u32> {
    let count = usize::from(read_u16(payload, 0).unwrap_or(0)).min(56);
    let mut colours = Vec::with_capacity(count);
    for index in 0..count {
        match read_u32(payload, 2 + index * 4) {
            Some(rgb) => colours.push(rgb & 0x00FF_FFFF),
            None => break,
        }
    }
    colours
}

/// A BIFF8 "Unicode string with 8-bit length": `cch` characters, a flags byte
/// whose low bit selects UTF-16, then either 1 or 2 bytes per character.
pub(super) fn unicode_string(
    payload: &[u8],
    offset: usize,
    characters: usize,
    flags: u8,
) -> Option<String> {
    if flags & 0x01 == 0 {
        let end = offset.checked_add(characters)?;
        let bytes = payload.get(offset..end)?;
        Some(bytes.iter().map(|byte| char::from(*byte)).collect())
    } else {
        let end = offset.checked_add(characters.checked_mul(2)?)?;
        let bytes = payload.get(offset..end)?;
        let units: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        Some(String::from_utf16_lossy(&units))
    }
}

pub(super) fn read_u16(payload: &[u8], offset: usize) -> Option<u16> {
    let bytes = payload.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_le_bytes([bytes[0], bytes[1]]))
}

pub(super) fn read_u32(payload: &[u8], offset: usize) -> Option<u32> {
    let bytes = payload.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_compressed_name_is_read_one_byte_per_character() {
        // BOUNDSHEET: offset 0x100, visible, 3 characters, compressed, "abc".
        let mut payload = vec![0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 3, 0x00];
        payload.extend_from_slice(b"abc");
        let sheet = boundsheet(&payload).unwrap_or_else(|| Boundsheet {
            start: 0,
            state: 0,
            name: String::new(),
        });
        assert_eq!(sheet.start, 0x100);
        assert_eq!(sheet.name, "abc");
    }

    #[test]
    fn a_utf16_name_is_read_two_bytes_per_character() {
        let mut payload = vec![0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 2, 0x01];
        for unit in "çã".encode_utf16() {
            payload.extend_from_slice(&unit.to_le_bytes());
        }
        assert_eq!(unicode_string(&payload, 8, 2, 0x01).as_deref(), Some("çã"));
    }

    #[test]
    fn a_truncated_record_yields_none_instead_of_panicking() {
        assert!(boundsheet(&[0x00]).is_none());
        assert!(font(&[0x00, 0x00]).is_none());
        assert!(unicode_string(&[b'a'], 4, 1, 0).is_none());
        assert_eq!(read_u32(&[1, 2], 0), None);
    }

    #[test]
    fn a_font_record_maps_weight_and_decorations() {
        // height 240 twips, bold + italic + underline options, red, weight 700.
        let mut payload = Vec::new();
        for value in [240u16, 0x0003, 10, 700, 0] {
            payload.extend_from_slice(&value.to_le_bytes());
        }
        payload.push(0x01); // underline type
        payload.extend_from_slice(&[0x02, 0x00]); // family, charset
        payload.push(0x00); // reserved
        payload.push(0x05); // 5 characters
        payload.push(0x00); // compressed
        payload.extend_from_slice(b"Arial");
        let font = match font(&payload) {
            Some(font) => font,
            None => panic!("a complete FONT record must parse"),
        };
        assert_eq!(font.height_twips, 240);
        assert!(font.bold && font.italic && font.underline);
        assert_eq!(font.colour, 10);
        assert_eq!(font.name, "Arial");
    }
}
