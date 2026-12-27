//! The structures Project stores its tables in.
//!
//! Inside the compound file, every table (tasks, resources, assignments) is
//! stored as the same set of streams:
//!
//! | Stream      | What it holds                                              |
//! |-------------|------------------------------------------------------------|
//! | `FixedMeta` | one small record per row, saying where its fixed data sits |
//! | `FixedData` | rows of fixed-width fields                                 |
//! | `VarMeta`   | an index of (row, field) to an offset in `Var2Data`        |
//! | `Var2Data`  | the variable-width values, mostly text                      |
//! | `Props`     | a key/value table of settings, including the field map     |
//!
//! Everything here is deliberately forgiving. These are undocumented layouts
//! read from files written by many versions of one program, so a structure that
//! does not parse yields nothing rather than an error: a plan that comes back
//! missing a column is far more useful than one that refuses to open.

use std::collections::HashMap;

// ---------------------------------------------------------------- reading

pub fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    let slice = data.get(at..at + 2)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

pub fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    let slice = data.get(at..at + 4)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

pub fn i32_at(data: &[u8], at: usize) -> Option<i32> {
    u32_at(data, at).map(|v| v as i32)
}

pub fn f64_at(data: &[u8], at: usize) -> Option<f64> {
    let slice = data.get(at..at + 8)?;
    let mut bytes = [0u8; 8];
    bytes.copy_from_slice(slice);
    Some(f64::from_le_bytes(bytes))
}

/// Text is stored as UTF-16, terminated by a null unit.
pub fn utf16_at(data: &[u8], at: usize) -> Option<String> {
    if at >= data.len() {
        return None;
    }
    let mut units = Vec::new();
    let mut cursor = at;
    while cursor + 1 < data.len() {
        let unit = u16::from_le_bytes([data[cursor], data[cursor + 1]]);
        if unit == 0 {
            break;
        }
        units.push(unit);
        cursor += 2;
        // Nothing in a plan is a megabyte of text; this is a runaway guard.
        if units.len() > 32_768 {
            break;
        }
    }
    Some(String::from_utf16_lossy(&units))
}

// ------------------------------------------------------------------ props

/// A key to value table. Values keep their raw bytes, since the meaning of a
/// key decides how to read it.
#[derive(Debug, Default, Clone)]
pub struct Props {
    items: HashMap<u32, Vec<u8>>,
}

impl Props {
    /// Bytes before the first entry.
    const HEADER: usize = 16;

    /// Parse a properties stream.
    ///
    /// The header's thirteenth and fourteenth bytes hold the number of
    /// entries. Each entry is then its data size, its key, one word that is
    /// not needed here, and finally the data itself, padded to an even length.
    ///
    /// Walking stops the moment an entry will not fit, so a stream that is
    /// damaged, truncated or simply not what was expected yields the entries
    /// read so far instead of nonsense.
    pub fn parse(data: &[u8]) -> Self {
        let mut items = HashMap::new();
        if data.len() < Self::HEADER {
            return Props { items };
        }

        let declared = u16_at(data, 12).unwrap_or(0) as usize;
        let mut at = Self::HEADER;
        let mut found = 0usize;

        while found < declared {
            // Each entry needs at least its own twelve byte preamble.
            if data.len().saturating_sub(at) < 12 {
                break;
            }
            let size = i32_at(data, at).unwrap_or(0);
            let key = u32_at(data, at + 4).unwrap_or(0);
            at += 12;

            if size < 1 || data.len().saturating_sub(at) < size as usize {
                break;
            }
            let size = size as usize;
            items.insert(key, data[at..at + size].to_vec());
            at += size;
            found += 1;

            // Entries are aligned on even byte boundaries.
            if !size.is_multiple_of(2) {
                at += 1;
            }
        }

        Props { items }
    }

    pub fn bytes(&self, key: u32) -> Option<&[u8]> {
        self.items.get(&key).map(|v| v.as_slice())
    }

    pub fn byte(&self, key: u32) -> Option<u8> {
        self.bytes(key)?.first().copied()
    }

    pub fn short(&self, key: u32) -> Option<u16> {
        u16_at(self.bytes(key)?, 0)
    }

    pub fn int(&self, key: u32) -> Option<i32> {
        i32_at(self.bytes(key)?, 0)
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }
}

// ------------------------------------------------------------- fixed data

/// Identifiers at or above this are the table's own bookkeeping, not rows.
const RESERVED_ID: u32 = 0xFFFF_0000;

/// One record of fixed-width fields.
#[derive(Debug, Clone)]
pub struct FixedRow {
    /// The row's own identifier, which the variable data is keyed by.
    pub id: u32,
    /// Where the row sits in the plan, as the author ordered it.
    pub position: Option<u32>,
    /// The leading flag word of this row's metadata item. See `FixedMeta`.
    pub flag: u16,
    pub data: Vec<u8>,
}

/// The records of a table, sliced out of `FixedData`.
#[derive(Debug, Default, Clone)]
pub struct FixedData {
    pub rows: Vec<FixedRow>,
}

impl FixedData {
    /// Cut `FixedData` into records using the offsets from `FixedMeta`.
    ///
    /// Each record runs from its own offset to the next one, and the last runs
    /// to the end of the stream. Offsets that fall outside the stream, or run
    /// backwards, are skipped rather than trusted.
    pub fn parse(meta: &FixedMeta, data: &[u8]) -> Self {
        let mut rows = Vec::with_capacity(meta.offsets.len());

        for (index, &start) in meta.offsets.iter().enumerate() {
            let end = meta
                .offsets
                .get(index + 1)
                .copied()
                .unwrap_or(data.len())
                .min(data.len());
            if start >= end {
                continue;
            }
            let record = &data[start..end];

            // A record opens with the position the row holds in the plan, then
            // its identifier. It is the identifier that the variable data is
            // keyed by, and the two diverge as soon as anything is deleted.
            let Some(position) = u32_at(record, 0) else { continue };
            let Some(id) = u32_at(record, 4) else { continue };

            // The table opens with a few short records that are not rows at
            // all; they are recognisable by an identifier in the reserved
            // range at the very top of the number space.
            if position >= RESERVED_ID || id >= RESERVED_ID {
                continue;
            }

            rows.push(FixedRow {
                id,
                position: Some(position),
                flag: meta.flags.get(index).copied().unwrap_or(0),
                data: record.to_vec(),
            });
        }

        FixedData { rows }
    }

    pub fn row(&self, id: u32) -> Option<&FixedRow> {
        self.rows.iter().find(|r| r.id == id)
    }
}

/// The header describing a `FixedData` stream.
///
/// The stream opens with a magic word, then a count, then the size of the data
/// stream it describes. After a sixteen byte header come the items, one per
/// record, each carrying the offset of its record within `FixedData`. Record
/// *sizes* are not stored: a record runs to wherever the next one begins,
/// which is how a table can hold records of two different widths, as the task
/// table does.
#[derive(Debug, Default, Clone)]
pub struct FixedMeta {
    pub record_count: u32,
    /// Offset of each record within `FixedData`, in order.
    pub offsets: Vec<usize>,
    /// The leading flag word of each item, in the same order as `offsets`.
    ///
    /// In the dependency table this word marks a link the user has since
    /// deleted: the record itself is left behind in the stream, so the flag is
    /// the only thing that tells a live link from a dead one.
    pub flags: Vec<u16>,
}

impl FixedMeta {
    /// Bytes before the first item.
    const HEADER: usize = 16;

    /// Every item of a metadata stream whole, in order.
    ///
    /// Beyond the flag word and the offset, an item carries a row's yes or no
    /// fields packed as single bits, such as whether a task is a summary.
    pub fn items(data: &[u8]) -> Vec<&[u8]> {
        let record_count = u32_at(data, 8).unwrap_or(0) as usize;
        if data.len() < Self::HEADER || record_count == 0 {
            return Vec::new();
        }
        let item = (data.len() - Self::HEADER) / record_count;
        if item == 0 {
            return Vec::new();
        }
        (0..record_count)
            .map(|index| &data[Self::HEADER + index * item..Self::HEADER + (index + 1) * item])
            .collect()
    }
    /// Where a record's position sits within an item.
    const ITEM_OFFSET: usize = 4;

    /// Read a metadata stream.
    ///
    /// The item width is not the same in every table: the task table uses 47
    /// bytes, resources 37, dependencies 10. Rather than assume, it is worked
    /// out by dividing what follows the header by the record count the header
    /// declares, which is self-describing and holds for every table.
    pub fn parse(data: &[u8]) -> Self {
        if data.len() < Self::HEADER {
            return FixedMeta::default();
        }

        let record_count = u32_at(data, 8).unwrap_or(0) as usize;
        let body = data.len() - Self::HEADER;
        if record_count == 0 || body / record_count < Self::ITEM_OFFSET + 4 {
            return FixedMeta {
                record_count: record_count as u32,
                offsets: Vec::new(),
                flags: Vec::new(),
            };
        }
        let item = body / record_count;

        let offsets = (0..record_count)
            .filter_map(|index| {
                let at = Self::HEADER + index * item + Self::ITEM_OFFSET;
                u32_at(data, at).map(|v| v as usize)
            })
            .collect();

        let flags = (0..record_count)
            .map(|index| u16_at(data, Self::HEADER + index * item).unwrap_or(0))
            .collect();

        FixedMeta {
            record_count: record_count as u32,
            offsets,
            flags,
        }
    }
}

// --------------------------------------------------------------- var data

/// Where one variable-width value lives.
#[derive(Debug, Clone, Copy)]
pub struct VarEntry {
    /// The row the value belongs to.
    pub id: u32,
    /// Which field of that row.
    pub field: u16,
    /// Offset into `Var2Data`.
    pub offset: u32,
}

/// The index into `Var2Data`.
///
/// Project writes a twenty-four byte header whose third word counts the
/// entries, then one twelve byte entry per value: the row it belongs to, where
/// it sits in `Var2Data`, and its field key. The key's upper half is a constant
/// table marker, so only its lower half identifies the field.
///
/// Earlier versions of this reader took the header to be thirty-two bytes and
/// each entry to open with its key. Read that way, every value is labelled
/// with the key of the entry before it, which is why the field keys this crate
/// used to look names up under were one place out. A stream whose declared
/// count does not account for its length exactly is still read the old way.
#[derive(Debug, Default, Clone)]
pub struct VarMeta {
    pub entries: Vec<VarEntry>,
}

impl VarMeta {
    const HEADER: usize = 32;
    const INDEXED_HEADER: usize = 24;
    const ITEM: usize = 12;

    pub fn parse(data: &[u8]) -> Self {
        let declared = u32_at(data, 8).unwrap_or(0) as usize;
        if declared > 0 && data.len() == Self::INDEXED_HEADER + declared * Self::ITEM {
            let entries = (0..declared)
                .filter_map(|index| {
                    let at = Self::INDEXED_HEADER + index * Self::ITEM;
                    Some(VarEntry {
                        id: u32_at(data, at)?,
                        offset: u32_at(data, at + 4)?,
                        field: (u32_at(data, at + 8)? & 0xFFFF) as u16,
                    })
                })
                .collect();
            return VarMeta { entries };
        }

        if data.len() <= Self::HEADER {
            return VarMeta::default();
        }

        let count = (data.len() - Self::HEADER) / Self::ITEM;
        let entries = (0..count)
            .filter_map(|index| {
                let at = Self::HEADER + index * Self::ITEM;
                let key = u32_at(data, at)?;
                Some(VarEntry {
                    field: (key & 0xFFFF) as u16,
                    id: u32_at(data, at + 4)?,
                    offset: u32_at(data, at + 8)?,
                })
            })
            .collect();

        VarMeta { entries }
    }
}

/// The variable-width values, looked up by row and field.
#[derive(Debug, Default, Clone)]
pub struct VarData {
    values: HashMap<(u32, u16), Vec<u8>>,
}

impl VarData {
    /// Pair the index with the data it points into.
    ///
    /// Each value is stored as its own length followed by its bytes, so the
    /// offset from the index locates the length and the value follows it.
    pub fn parse(meta: &VarMeta, data: &[u8]) -> Self {
        let mut values = HashMap::new();

        for entry in &meta.entries {
            let at = entry.offset as usize;
            let Some(length) = u32_at(data, at) else {
                continue;
            };
            let length = length as usize;
            let from = at + 4;
            // Skip anything claiming to run past the end of the stream.
            if length == 0 || from + length > data.len() {
                continue;
            }
            values.insert((entry.id, entry.field), data[from..from + length].to_vec());
        }

        VarData { values }
    }

    pub fn bytes(&self, id: u32, field: u16) -> Option<&[u8]> {
        self.values.get(&(id, field)).map(|v| v.as_slice())
    }

    /// A text value, which is how names and notes are stored.
    pub fn text(&self, id: u32, field: u16) -> Option<String> {
        let bytes = self.bytes(id, field)?;
        let text = utf16_at(bytes, 0)?;
        if text.is_empty() {
            None
        } else {
            Some(text)
        }
    }

    pub fn len(&self) -> usize {
        self.values.len()
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn le32(value: u32) -> [u8; 4] {
        value.to_le_bytes()
    }

    #[test]
    fn numbers_are_read_little_endian_and_bounds_are_respected() {
        let data = [0x01, 0x02, 0x03, 0x04];
        assert_eq!(u16_at(&data, 0), Some(0x0201));
        assert_eq!(u32_at(&data, 0), Some(0x04030201));
        // Reading off the end yields nothing rather than panicking.
        assert_eq!(u32_at(&data, 2), None);
        assert_eq!(u16_at(&data, 9), None);
    }

    #[test]
    fn text_is_read_until_its_terminator() {
        let mut bytes = Vec::new();
        for unit in "Survey".encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        bytes.extend_from_slice(&[0, 0]);
        bytes.extend_from_slice(&[0x41, 0x00]); // beyond the terminator

        assert_eq!(utf16_at(&bytes, 0).as_deref(), Some("Survey"));
    }

    /// Build a properties stream holding one entry.
    fn props_with(key: u32, value: &[u8]) -> Vec<u8> {
        let mut stream = vec![0u8; 16];
        stream[12..14].copy_from_slice(&1u16.to_le_bytes()); // one entry
        stream.extend_from_slice(&(value.len() as u32).to_le_bytes());
        stream.extend_from_slice(&key.to_le_bytes());
        stream.extend_from_slice(&le32(0)); // unused
        stream.extend_from_slice(value);
        stream
    }

    #[test]
    fn props_reads_an_entry_by_its_key() {
        let props = Props::parse(&props_with(42, &le32(0xAB)));
        assert_eq!(props.len(), 1);
        assert_eq!(props.byte(42), Some(0xAB));
        assert_eq!(props.int(42), Some(0xAB));
        assert!(props.bytes(999).is_none());
    }

    #[test]
    fn props_stops_when_an_entry_will_not_fit() {
        let mut stream = vec![0u8; 16];
        stream[12..14].copy_from_slice(&2u16.to_le_bytes()); // claims two
        stream.extend_from_slice(&le32(0xFFFF)); // but this one is impossible
        stream.extend_from_slice(&le32(7));
        stream.extend_from_slice(&le32(0));

        assert!(Props::parse(&stream).is_empty());
    }

    #[test]
    fn props_keeps_odd_length_entries_aligned() {
        // Two entries, the first an odd length, so the second only lands
        // correctly if the padding byte is accounted for.
        let mut stream = vec![0u8; 16];
        stream[12..14].copy_from_slice(&2u16.to_le_bytes());
        stream.extend_from_slice(&le32(3));
        stream.extend_from_slice(&le32(1));
        stream.extend_from_slice(&le32(0));
        stream.extend_from_slice(&[0xAA, 0xBB, 0xCC]);
        stream.push(0); // alignment
        stream.extend_from_slice(&le32(4));
        stream.extend_from_slice(&le32(2));
        stream.extend_from_slice(&le32(0));
        stream.extend_from_slice(&le32(0x1234));

        let props = Props::parse(&stream);
        assert_eq!(props.len(), 2, "the padded entry must not derail the next");
        assert_eq!(props.int(2), Some(0x1234));
    }

    #[test]
    fn an_empty_or_tiny_stream_parses_to_nothing() {
        assert!(Props::parse(&[]).is_empty());
        assert!(Props::parse(&[1, 2, 3]).is_empty());
        assert!(FixedMeta::parse(&[]).offsets.is_empty());
        assert!(VarMeta::parse(&[]).entries.is_empty());
    }

    /// Build a record of eight bytes: position, then identifier.
    fn record(position: u32, id: u32) -> Vec<u8> {
        let mut r = Vec::new();
        r.extend_from_slice(&position.to_le_bytes());
        r.extend_from_slice(&id.to_le_bytes());
        r
    }

    #[test]
    fn the_metadata_item_width_is_derived_from_the_record_count() {
        // Three records in a stream whose body is thirty bytes means ten byte
        // items, which is what the dependency table uses. Assuming the task
        // table's forty-seven would read the offsets out of the wrong places.
        let mut data = vec![0u8; 16];
        data[8..12].copy_from_slice(&3u32.to_le_bytes());
        for (index, offset) in [0u32, 20, 40].iter().enumerate() {
            let mut item = vec![0u8; 10];
            // The leading word marks a record the user has deleted.
            item[0..2].copy_from_slice(&(index as u16).to_le_bytes());
            item[4..8].copy_from_slice(&offset.to_le_bytes());
            data.extend_from_slice(&item);
        }

        let meta = FixedMeta::parse(&data);
        assert_eq!(meta.offsets, vec![0, 20, 40]);
        assert_eq!(meta.flags, vec![0, 1, 2], "the delete flag is kept per item");
    }

    #[test]
    fn records_run_from_their_own_offset_to_the_next() {
        let meta = FixedMeta {
            record_count: 3,
            offsets: vec![0, 8, 16],
            flags: Vec::new(),
        };
        let mut data = Vec::new();
        data.extend_from_slice(&record(1, 10));
        data.extend_from_slice(&record(2, 20));
        data.extend_from_slice(&record(3, 30));

        let fixed = FixedData::parse(&meta, &data);
        assert_eq!(fixed.rows.len(), 3);
        // The identifier is the second word, not the first.
        assert_eq!(fixed.rows[0].id, 10);
        assert_eq!(fixed.rows[0].position, Some(1));
        assert_eq!(fixed.row(30).and_then(|r| r.position), Some(3));
    }

    #[test]
    fn records_of_different_widths_are_handled() {
        // The task table opens with short bookkeeping records before the wide
        // ones, so widths within a single table are not uniform.
        let meta = FixedMeta {
            record_count: 2,
            offsets: vec![0, 8],
            flags: Vec::new(),
        };
        let mut data = Vec::new();
        data.extend_from_slice(&record(1, 10));
        data.extend_from_slice(&record(2, 20));
        data.extend_from_slice(&[0u8; 16]); // the second record is wider

        let fixed = FixedData::parse(&meta, &data);
        assert_eq!(fixed.rows[0].data.len(), 8);
        assert_eq!(fixed.rows[1].data.len(), 24, "the last record runs to the end");
    }

    #[test]
    fn the_tables_own_bookkeeping_rows_are_not_treated_as_data() {
        let meta = FixedMeta {
            record_count: 2,
            offsets: vec![0, 8],
            flags: Vec::new(),
        };
        let mut data = Vec::new();
        data.extend_from_slice(&record(0xFFFF_0000, 0));
        data.extend_from_slice(&record(1, 10));

        let fixed = FixedData::parse(&meta, &data);
        assert_eq!(fixed.rows.len(), 1, "the reserved row must be skipped");
        assert_eq!(fixed.rows[0].id, 10);
    }

    #[test]
    fn an_offset_past_the_stream_is_skipped() {
        let meta = FixedMeta {
            record_count: 2,
            offsets: vec![0, 500],
            flags: Vec::new(),
        };
        let fixed = FixedData::parse(&meta, &record(1, 10));
        assert_eq!(fixed.rows.len(), 1);
    }

    #[test]
    fn var_data_pairs_the_index_with_its_values() {
        // A thirty-two byte header, then one entry: field 1 of row 5, whose
        // value sits at the start of the data stream. The field key carries a
        // constant table marker in its upper half.
        let mut meta_stream = vec![0u8; 32];
        meta_stream.extend_from_slice(&le32(0x0B40_0001)); // field key
        meta_stream.extend_from_slice(&le32(5)); // row
        meta_stream.extend_from_slice(&le32(0)); // offset

        let meta = VarMeta::parse(&meta_stream);
        assert_eq!(meta.entries.len(), 1);
        assert_eq!(meta.entries[0].id, 5);
        assert_eq!(meta.entries[0].field, 1, "only the low half names the field");

        // Data: a length, then "Hi" as UTF-16 with its terminator.
        let mut data = Vec::new();
        let mut text = Vec::new();
        for unit in "Hi".encode_utf16() {
            text.extend_from_slice(&unit.to_le_bytes());
        }
        text.extend_from_slice(&[0, 0]);
        data.extend_from_slice(&le32(text.len() as u32));
        data.extend_from_slice(&text);

        let values = VarData::parse(&meta, &data);
        assert_eq!(values.text(5, 1).as_deref(), Some("Hi"));
        assert!(values.text(9, 1).is_none());
    }

    #[test]
    fn var_meta_in_the_layout_project_writes_is_read_row_first() {
        // Twenty-four bytes of header declaring two entries, then each entry
        // as row, offset, key.
        let mut meta_stream = vec![0u8; 24];
        meta_stream[0..4].copy_from_slice(&le32(0xFADF_ADBA));
        meta_stream[8..12].copy_from_slice(&le32(2));
        for (row, offset, key) in [(7u32, 0u32, 0x0B40_000Eu32), (7, 12, 0x0B40_000F)] {
            meta_stream.extend_from_slice(&le32(row));
            meta_stream.extend_from_slice(&le32(offset));
            meta_stream.extend_from_slice(&le32(key));
        }

        let meta = VarMeta::parse(&meta_stream);
        assert_eq!(meta.entries.len(), 2);
        assert_eq!(meta.entries[0].id, 7);
        assert_eq!(meta.entries[0].field, 14);
        assert_eq!(meta.entries[1].offset, 12);
        assert_eq!(meta.entries[1].field, 15);
    }

    #[test]
    fn metadata_items_are_returned_whole() {
        let mut data = vec![0u8; 16];
        data[8..12].copy_from_slice(&2u32.to_le_bytes());
        data.extend_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
        data.extend_from_slice(&[11, 12, 13, 14, 15, 16, 17, 18, 19, 20]);
        let items = FixedMeta::items(&data);
        assert_eq!(items.len(), 2);
        assert_eq!(items[1][0], 11);
        assert_eq!(items[1].len(), 10);
    }

    #[test]
    fn a_var_entry_pointing_outside_the_stream_is_dropped() {
        let meta = VarMeta {
            entries: vec![VarEntry {
                id: 1,
                field: 0,
                offset: 900,
            }],
        };
        let values = VarData::parse(&meta, &[0u8; 16]);
        assert!(values.is_empty());
    }
}
