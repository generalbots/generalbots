//! Writing a plan as an MPP14 file.
//!
//! The file is built the way Project 2016 lays one out: the same storages, the
//! same streams in each table, records of the same widths with each field at
//! the offset Project uses for it, and field maps that say so. What is written
//! is the subset of fields this crate's model carries; everything else in a
//! record is left zero, or "no date" for dates.
//!
//! `/   214` gets the minimal presentation storages MPXJ and ProjectLibre
//! require to open an MPP14 file: empty view, filter and grouping streams and
//! table/filter `Props`. Hyperlinks, the names given to spare fields and their
//! lookup lists, and anything else the model does not hold are not written.

use std::io::{Cursor, Write};

use crate::layout::{
    self, category, prop, TableKeys, BOOKINGS, BOOKING_BASE, BOOKING_KEYS, CALENDARS,
    CALENDAR_BASE, CALENDAR_KEYS, DEPENDENCIES, DEPENDENCY_BASE, DEPENDENCY_KEYS, EMPTY_TABLES,
    MAGIC, NO_DATE, RESOURCES, RESOURCE_BASE, RESOURCE_KEYS, ROOT, ROOT_PROPS, TASKS,
    TASK_BASE, TASK_KEYS,
};
use crate::model::{
    Accrual, Calendar, CustomField, CustomKind, CustomValue, Plan, Resource, Task,
};
use crate::MppError;

/// The class identifier Project gives its documents.
const PROJECT_CLSID: uuid::Uuid = uuid::Uuid::from_u128(0x74B7_8F3A_C8C8_11D1_BE11_00C0_4FB6_FAF1);
const APPLICATION: &str = "Microsoft.Project 16.0";
const FORMAT: &str = "MSProject.MPP14";
const PROGRAM_ID: &str = "MSProject.Project.9";
/// Root storage Project 2014+ uses for presentation tables, filters and views.
const PRESENTATION_ROOT: &str = "/   214";
/// Table `Props` key shared by custom-field values and field-name aliases.
const TABLE_CUSTOM_FIELDS: u32 = 0x0440_0001;

/// Build a whole file in memory.
pub fn to_bytes(plan: &Plan) -> Result<Vec<u8>, MppError> {
    let mut file = cfb::CompoundFile::create_with_version(cfb::Version::V3, Cursor::new(Vec::new()))?;
    file.set_storage_clsid("/", PROJECT_CLSID)?;

    put(&mut file, "/\u{1}CompObj", &comp_obj())?;
    put(&mut file, "/\u{5}SummaryInformation", &summary_information(plan))?;
    put(
        &mut file,
        "/\u{5}DocumentSummaryInformation",
        &document_summary_information(plan),
    )?;
    put(&mut file, ROOT_PROPS, &root_props())?;

    file.create_storage(ROOT)?;
    let tables = [
        (TASKS, task_table(plan)?),
        (RESOURCES, resource_table(plan)?),
        (CALENDARS, calendar_table(plan)?),
        (BOOKINGS, booking_table(plan)?),
        (DEPENDENCIES, dependency_table(plan)),
    ];

    let mut props = project_props(plan)?;
    let mut names: Vec<&str> = Vec::new();
    for (name, table) in &tables {
        let streams = table.streams();
        props.extend(table.bookkeeping(streams.var2_data.len()));
        let at = format!("{ROOT}/{name}");
        file.create_storage(&at)?;
        if table.has_props {
            let props_bytes = if matches!(*name, TASKS | RESOURCES | BOOKINGS) {
                props_stream(&[Prop::blob(TABLE_CUSTOM_FIELDS, vec![0u8; 12])])
            } else {
                props_stream(&[])
            };
            put(&mut file, &format!("{at}/Props"), &props_bytes)?;
        }
        put(&mut file, &format!("{at}/VarMeta"), &streams.var_meta)?;
        put(&mut file, &format!("{at}/Var2Data"), &streams.var2_data)?;
        put(&mut file, &format!("{at}/FixedData"), &streams.fixed_data)?;
        put(&mut file, &format!("{at}/FixedMeta"), &streams.fixed_meta)?;
        put(&mut file, &format!("{at}/Fixed2Data"), &streams.fixed2_data)?;
        put(&mut file, &format!("{at}/Fixed2Meta"), &streams.fixed2_meta)?;
        names.push(name);
    }

    for name in EMPTY_TABLES {
        let at = format!("{ROOT}/{name}");
        file.create_storage(&at)?;
        put(&mut file, &format!("{at}/VarMeta"), &var_meta_header(0, 0))?;
        // Project leaves out the value stream of the one table that never
        // has values.
        if name != "TBkndLabelAssociation" {
            put(&mut file, &format!("{at}/Var2Data"), &[])?;
        }
        put(&mut file, &format!("{at}/FixedData"), &[])?;
        put(&mut file, &format!("{at}/FixedMeta"), &fixed_meta_header(4, 0, 0))?;
        if name == "TBkndOutlCode" {
            put(&mut file, &format!("{at}/Fixed2Data"), &[])?;
            put(&mut file, &format!("{at}/Fixed2Meta"), &fixed_meta_header(4, 0, 0))?;
        }
        names.push(name);
    }

    props.push(Prop::text(prop::TABLES, &names.join(",")));
    put(&mut file, &format!("{ROOT}/Props"), &props_stream(&props))?;
    write_presentation(&mut file)?;

    file.flush()?;
    Ok(file.into_inner().into_inner())
}

fn put(
    file: &mut cfb::CompoundFile<Cursor<Vec<u8>>>,
    path: &str,
    bytes: &[u8],
) -> Result<(), MppError> {
    file.create_stream(path)?.write_all(bytes)?;
    Ok(())
}

/// Minimal `/   214` presentation storage required by Microsoft Project and
/// independent MPP14 readers (MPXJ/ProjectLibre). The tables carry valid empty
/// stream headers; views, filters and saved view state stay empty.
fn write_presentation(file: &mut cfb::CompoundFile<Cursor<Vec<u8>>>) -> Result<(), MppError> {
    file.create_storage(PRESENTATION_ROOT)?;
    put(file, &format!("{PRESENTATION_ROOT}/Props"), &props_stream(&[]))?;
    for name in [
        "CV_iew", "CReport", "CGrouping", "CFilter", "CTable", "CEdl", "CMap", "CDrawing",
    ] {
        let at = format!("{PRESENTATION_ROOT}/{name}");
        file.create_storage(&at)?;
        put(file, &format!("{at}/VarMeta"), &var_meta_header(0, 0))?;
        put(file, &format!("{at}/Var2Data"), &[])?;
        put(file, &format!("{at}/FixedMeta"), &fixed_meta_header(4, 0, 0))?;
        put(file, &format!("{at}/FixedData"), &[])?;
    }
    file.create_storage(&format!("{PRESENTATION_ROOT}/CVba"))?;
    Ok(())
}

// ------------------------------------------------------------- encodings

/// A timestamp as Project writes it: tenths of a minute into the day, then
/// the day number where 1 is 1984-01-01 (day 0 is 1983-12-31). "No date" is
/// all ones.
fn timestamp(at: Option<chrono::NaiveDateTime>) -> Result<[u8; 4], MppError> {
    let Some(at) = at else {
        return Ok(NO_DATE.to_le_bytes());
    };
    let days = crate::calendar_data::day_number(at.date())?;
    if days == 0 {
        return Err(MppError::Malformed(format!("{at} is before Project's calendar begins")));
    }
    let tenths = ((at - at.date().and_hms_opt(0, 0, 0).expect("midnight")).num_minutes() * 10) as u16;
    let mut out = [0u8; 4];
    out[0..2].copy_from_slice(&tenths.to_le_bytes());
    out[2..4].copy_from_slice(&days.to_le_bytes());
    Ok(out)
}

/// A span of working minutes in tenths of a minute.
fn tenths(minutes: i64) -> Result<i32, MppError> {
    minutes
        .checked_mul(10)
        .and_then(|t| i32::try_from(t).ok())
        .ok_or_else(|| MppError::Malformed(format!("{minutes} minutes is too long to store")))
}

/// Text as Project stores it: UTF-16 with a terminator.
fn utf16(text: &str) -> Vec<u8> {
    let mut out: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    out.extend_from_slice(&[0, 0]);
    out
}

/// A stable identifier for a row, built from its table and identifier so the
/// same plan always writes the same file.
fn guid(table: TableKeys, uid: u32) -> [u8; 16] {
    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&uid.to_le_bytes());
    out[4..6].copy_from_slice(&(table.number as u16).to_le_bytes());
    // Version 4, RFC 4122 variant, so it is a well formed GUID.
    out[6..8].copy_from_slice(&0x4000u16.to_le_bytes());
    out[8] = 0x80;
    out[9..16].copy_from_slice(b"alterio");
    out
}

/// Place a value at an offset within a record.
fn set(record: &mut [u8], offset: usize, bytes: &[u8]) {
    record[offset..offset + bytes.len()].copy_from_slice(bytes);
}

// ------------------------------------------------------------- structures

/// A `FixedMeta` header: the magic word, a word Project sets per table, the
/// record count, and the length of the data stream described.
fn fixed_meta_header(word: u32, count: usize, data_len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(16);
    out.extend_from_slice(&MAGIC.to_le_bytes());
    out.extend_from_slice(&word.to_le_bytes());
    out.extend_from_slice(&(count as u32).to_le_bytes());
    out.extend_from_slice(&(data_len as u32).to_le_bytes());
    out
}

/// A `VarMeta` header: the magic word, the entry count, and the length of
/// `Var2Data`.
fn var_meta_header(count: usize, data_len: usize) -> Vec<u8> {
    let mut out = vec![0u8; 24];
    set(&mut out, 0, &MAGIC.to_le_bytes());
    set(&mut out, 8, &(count as u32).to_le_bytes());
    set(&mut out, 20, &(data_len as u32).to_le_bytes());
    out
}

/// One entry of a properties stream.
struct Prop {
    key: u32,
    value: Vec<u8>,
    /// The third word of the entry, which Project sets to the size of a
    /// number and leaves zero for text and larger values.
    word: u32,
}

impl Prop {
    fn number(key: u32, value: &[u8]) -> Prop {
        Prop { key, value: value.to_vec(), word: value.len() as u32 }
    }
    fn short(key: u32, value: u16) -> Prop {
        Prop::number(key, &value.to_le_bytes())
    }
    fn int(key: u32, value: u32) -> Prop {
        Prop::number(key, &value.to_le_bytes())
    }
    fn text(key: u32, text: &str) -> Prop {
        Prop { key, value: utf16(text), word: 0 }
    }
    fn blob(key: u32, value: Vec<u8>) -> Prop {
        Prop { key, value, word: 0 }
    }
}

/// A properties stream: its length less four, twice, a constant word, the
/// entry count, then the entries padded to even lengths.
fn props_stream(entries: &[Prop]) -> Vec<u8> {
    let mut body = Vec::new();
    for entry in entries {
        body.extend_from_slice(&(entry.value.len() as u32).to_le_bytes());
        body.extend_from_slice(&entry.key.to_le_bytes());
        body.extend_from_slice(&entry.word.to_le_bytes());
        body.extend_from_slice(&entry.value);
        if !entry.value.len().is_multiple_of(2) {
            body.push(0);
        }
    }
    let size = (16 + body.len() - 4) as u32;
    let mut out = Vec::with_capacity(16 + body.len());
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&0x0001_0000u32.to_le_bytes());
    out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    out
}

/// One 28 byte field map entry.
#[derive(Clone, Copy)]
struct MapEntry {
    /// Offset within a fixed record, or `None` for variable data.
    offset: Option<usize>,
    location: u32,
    index: u16,
    flags: u32,
    category: u16,
    size: u16,
}

impl MapEntry {
    fn fixed((index, offset): (u16, usize), category: u16, size: u16) -> MapEntry {
        MapEntry { offset: Some(offset), location: 0x0A, index, flags: 0x28, category, size }
    }
    fn text(index: u16) -> MapEntry {
        MapEntry {
            offset: None,
            location: 0x04,
            index,
            flags: 0xC8,
            category: category::TEXT,
            size: 512,
        }
    }
    fn blob(index: u16, location: u32, flags: u32) -> MapEntry {
        MapEntry { offset: None, location, index, flags, category: category::BLOB, size: 0 }
    }
    /// A number, date or span kept in the variable data, with the location
    /// and flag words Project 2016 gives such fields.
    fn var(index: u16, category: u16, size: u16, flags: u32) -> MapEntry {
        MapEntry { offset: None, location: 0x06, index, flags, category, size }
    }
    /// The map entry for one spare field, in the shape Project gives it.
    /// Flags have none: they are metadata bits, which Project describes with
    /// a different kind of entry that this crate does not write.
    fn custom(field: CustomField, index: u16) -> Option<MapEntry> {
        /// Flags Project 2016 sets on spare fields kept in the variable data.
        const SPARE: u32 = 0xEA;
        Some(match field.kind {
            CustomKind::Text => MapEntry { flags: 0xCA, ..MapEntry::text(index) },
            CustomKind::Number => MapEntry::var(index, category::NUMBER, 8, SPARE),
            CustomKind::Cost => MapEntry::var(index, category::AMOUNT, 8, SPARE),
            CustomKind::Duration => MapEntry::var(index, category::INT, 4, SPARE),
            CustomKind::Date | CustomKind::Start | CustomKind::Finish => {
                MapEntry::var(index, category::DATE, 4, SPARE)
            }
            CustomKind::Flag => return None,
        })
    }

    fn encode(self, base: u32) -> [u8; 28] {
        let mut out = [0u8; 28];
        let offset = self.offset.map(|o| o as u16).unwrap_or(0xFFFF);
        set(&mut out, 4, &offset.to_le_bytes());
        if self.offset.is_none() {
            out[7] = 0x02;
        }
        set(&mut out, 8, &self.location.to_le_bytes());
        set(&mut out, 12, &(base | self.index as u32).to_le_bytes());
        set(&mut out, 16, &self.flags.to_le_bytes());
        set(&mut out, 20, &self.category.to_le_bytes());
        set(&mut out, 22, &self.size.to_le_bytes());
        out
    }
}

/// One row of a table about to be written.
struct Row {
    /// Bookkeeping rows carry 4, live rows 0.
    flag: u16,
    data: Vec<u8>,
    data2: Vec<u8>,
    /// Bits to set in the `FixedMeta` and `Fixed2Meta` items, as (byte, bit).
    meta_bits: Vec<(usize, u8)>,
    meta2_bits: Vec<(usize, u8)>,
}

impl Row {
    fn live(data: Vec<u8>, data2: Vec<u8>) -> Row {
        Row { flag: 0, data, data2, meta_bits: Vec::new(), meta2_bits: Vec::new() }
    }

    /// One of the short rows a table opens with, numbered from zero.
    fn reserved(number: u32, width2: usize) -> Row {
        let mut data = vec![0u8; 16];
        set(&mut data, 0, &(number as u16).to_le_bytes());
        set(&mut data, 2, &0xFFFFu16.to_le_bytes());
        Row {
            flag: 4,
            data,
            data2: vec![0u8; width2],
            meta_bits: vec![(8, 3)],
            meta2_bits: Vec::new(),
        }
    }
}

/// A table ready to be laid out as streams.
struct Table {
    keys: TableKeys,
    base: u32,
    /// The second word of the `FixedMeta` header.
    header_word: u32,
    fixed_width: usize,
    fixed2_width: usize,
    meta_width: usize,
    meta2_width: usize,
    has_props: bool,
    map: Vec<MapEntry>,
    rows: Vec<Row>,
    /// (row identifier, field key, value).
    values: Vec<(u32, u16, Vec<u8>)>,
}

struct Streams {
    fixed_meta: Vec<u8>,
    fixed_data: Vec<u8>,
    fixed2_meta: Vec<u8>,
    fixed2_data: Vec<u8>,
    var_meta: Vec<u8>,
    var2_data: Vec<u8>,
}

impl Table {
    fn streams(&self) -> Streams {
        let (fixed_meta, fixed_data) =
            meta_and_data(self.header_word, self.meta_width, &self.rows, |r| (&r.data, &r.meta_bits));
        let (fixed2_meta, fixed2_data) =
            meta_and_data(4, self.meta2_width, &self.rows, |r| (&r.data2, &r.meta2_bits));

        let mut values: Vec<&(u32, u16, Vec<u8>)> = self.values.iter().collect();
        values.sort_by_key(|(uid, key, _)| (*uid, *key));
        let mut var2_data = Vec::new();
        let mut index = Vec::new();
        for (uid, key, value) in values {
            index.extend_from_slice(&uid.to_le_bytes());
            index.extend_from_slice(&(var2_data.len() as u32).to_le_bytes());
            index.extend_from_slice(&(self.base | *key as u32).to_le_bytes());
            var2_data.extend_from_slice(&(value.len() as u32).to_le_bytes());
            var2_data.extend_from_slice(value);
        }
        let mut var_meta = var_meta_header(index.len() / 12, var2_data.len());
        var_meta.extend_from_slice(&index);

        Streams { fixed_meta, fixed_data, fixed2_meta, fixed2_data, var_meta, var2_data }
    }

    fn field_map(&self) -> Vec<u8> {
        self.map.iter().flat_map(|e| e.encode(self.base)).collect()
    }

    /// The table's entries in the project properties.
    fn bookkeeping(&self, var_len: usize) -> Vec<Prop> {
        let keys = self.keys;
        let map = self.field_map();
        let entries = self.map.len() as u32;
        vec![
            Prop::int(keys.record_count(), self.rows.len() as u32),
            Prop::int(keys.var_size(), var_len as u32),
            Prop::int(keys.legacy_map_entries(), entries),
            Prop::int(keys.fixed_width(), self.fixed_width as u32),
            Prop::blob(keys.map_legacy(), map.clone()),
            Prop::blob(keys.map(), map),
            Prop::int(keys.map_entries(), entries),
            Prop::int(keys.fixed2_width(), self.fixed2_width as u32),
            Prop::int(keys.marker(), 1),
        ]
    }
}

/// Lay rows out as a metadata stream and the data stream it describes.
fn meta_and_data<'a>(
    header_word: u32,
    width: usize,
    rows: &'a [Row],
    part: impl Fn(&'a Row) -> (&'a Vec<u8>, &'a Vec<(usize, u8)>),
) -> (Vec<u8>, Vec<u8>) {
    let mut data = Vec::new();
    let mut items = Vec::new();
    for row in rows {
        let (bytes, bits) = part(row);
        let mut item = vec![0u8; width];
        set(&mut item, 0, &row.flag.to_le_bytes());
        set(&mut item, 4, &(data.len() as u32).to_le_bytes());
        for &(byte, bit) in bits {
            item[byte] |= 1 << bit;
        }
        items.extend_from_slice(&item);
        data.extend_from_slice(bytes);
    }
    let mut meta = fixed_meta_header(header_word, rows.len(), data.len());
    meta.extend_from_slice(&items);
    (meta, data)
}

// ------------------------------------------------------------------ tasks

fn task_table(plan: &Plan) -> Result<Table, MppError> {
    use layout::task::*;

    // In offset order within each block: the reader, like Project's own
    // layout, tells the blocks apart by the offsets starting again.
    let mut map = vec![
        MapEntry::fixed(ID, category::INT, 4),
        MapEntry::fixed(UID, category::INT, 4),
        MapEntry::fixed(WORK, category::AMOUNT, 8),
        MapEntry::fixed(ACTUAL_WORK, category::AMOUNT, 8),
        MapEntry::fixed(REMAINING_WORK, category::AMOUNT, 8),
        MapEntry::fixed(COST, category::AMOUNT, 8),
        MapEntry::fixed(ACTUAL_COST, category::AMOUNT, 8),
        MapEntry::fixed(FIXED_COST, category::AMOUNT, 8),
        MapEntry::fixed(REMAINING_COST, category::AMOUNT, 8),
        MapEntry::fixed(CONSTRAINT_TYPE, category::SHORT, 2),
        MapEntry::fixed(CONSTRAINT_DATE, category::DATE, 4),
        MapEntry::fixed(PRIORITY, category::SHORT, 2),
        MapEntry::fixed(DURATION, category::INT, 4),
        MapEntry::fixed(REMAINING_DURATION, category::INT, 4),
        MapEntry::fixed(PERCENT_COMPLETE, category::SHORT, 2),
        MapEntry::fixed(START, category::DATE, 4),
        MapEntry::fixed(FINISH, category::DATE, 4),
        MapEntry::fixed(EARLY_START, category::DATE, 4),
        MapEntry::fixed(EARLY_FINISH, category::DATE, 4),
        MapEntry::fixed(LATE_START, category::DATE, 4),
        MapEntry::fixed(LATE_FINISH, category::DATE, 4),
        MapEntry::fixed(ACTUAL_START, category::DATE, 4),
        MapEntry::fixed(ACTUAL_FINISH, category::DATE, 4),
        MapEntry::fixed(CREATED, category::DATE, 4),
        MapEntry::fixed(UNKNOWN_178, category::SHORT, 2),
        MapEntry::fixed(DURATION_UNITS, category::SHORT, 2),
        MapEntry::fixed(FIXED_COST_ACCRUAL, category::SHORT, 2),
        MapEntry::fixed(OUTLINE_LEVEL, category::SHORT, 2),
        MapEntry::fixed(DEADLINE, category::DATE, 4),
        // The second block opens again from offset zero.
        MapEntry::fixed(GUID, category::GUID, 16),
        MapEntry::text(NAME),
        MapEntry::blob(NOTES, 0x04, 0xCA),
        MapEntry { flags: 0xCA, ..MapEntry::text(CONTACT) },
    ];
    for slot in 0..crate::model::BASELINE_COUNT {
        let Some(fields) = baseline(slot) else { continue };
        // Project marks every baseline after the first with a high bit.
        let flags = if slot == 0 { 0xE8 } else { 0x80E8 };
        map.extend([
            MapEntry::var(fields.work, category::AMOUNT, 8, flags),
            MapEntry::var(fields.cost, category::AMOUNT, 8, flags),
            MapEntry::var(fields.duration, category::INT, 4, flags),
            MapEntry::var(fields.duration_units, category::SHORT, 2, flags),
            MapEntry::var(fields.start, category::DATE, 4, flags),
            MapEntry::var(fields.finish, category::DATE, 4, flags),
        ]);
    }
    for field in layout::custom::all() {
        if let Some(entry) = layout::custom::task(field).and_then(|index| MapEntry::custom(field, index)) {
            map.push(entry);
        }
    }
    for (_, units) in DURATION_UNITS_OF {
        map.push(MapEntry::var(units, category::SHORT, 2, 0xEA));
    }

    let mut table = Table {
        keys: TASK_KEYS,
        base: TASK_BASE,
        header_word: 6,
        fixed_width: FIXED_WIDTH,
        fixed2_width: FIXED2_WIDTH,
        meta_width: META_WIDTH,
        meta2_width: META2_WIDTH,
        has_props: true,
        map,
        rows: (0..RESERVED_ROWS).map(|n| Row::reserved(n, FIXED2_WIDTH)).collect(),
        values: Vec::new(),
    };

    for (position, task) in ordered(plan) {
        let mut data = vec![0u8; FIXED_WIDTH];
        for (_, offset) in [
            CONSTRAINT_DATE,
            START,
            FINISH,
            EARLY_START,
            EARLY_FINISH,
            LATE_START,
            LATE_FINISH,
            ACTUAL_START,
            ACTUAL_FINISH,
            CREATED,
            DEADLINE,
        ] {
            set(&mut data, offset, &NO_DATE.to_le_bytes());
        }
        let duration = task.duration_minutes.unwrap_or(0).max(0);
        let percent = task.percent_complete.unwrap_or(0).min(100);
        let remaining = duration * (100 - percent as i64) / 100;

        set(&mut data, ID.1, &position.to_le_bytes());
        set(&mut data, UID.1, &task.uid.to_le_bytes());
        set(&mut data, CONSTRAINT_TYPE.1, &task.constraint.map(|c| c.code()).unwrap_or(0).to_le_bytes());
        set(&mut data, CONSTRAINT_DATE.1, &timestamp(task.constraint_date)?);
        set(&mut data, PRIORITY.1, &DEFAULT_PRIORITY.to_le_bytes());
        set(&mut data, DURATION.1, &tenths(duration)?.to_le_bytes());
        set(&mut data, REMAINING_DURATION.1, &tenths(remaining)?.to_le_bytes());
        set(&mut data, PERCENT_COMPLETE.1, &(percent as u16).to_le_bytes());
        for (field, at) in [
            (START, task.start),
            (FINISH, task.finish),
            (EARLY_START, task.start),
            (EARLY_FINISH, task.finish),
            (LATE_START, task.start),
            (LATE_FINISH, task.finish),
        ] {
            set(&mut data, field.1, &timestamp(at)?);
        }
        set(&mut data, UNKNOWN_178.1, &8u16.to_le_bytes());
        set(&mut data, DURATION_UNITS.1, &DAYS_UNIT.to_le_bytes());
        let accrual = task.fixed_cost_accrual.unwrap_or(Accrual::Prorated);
        set(&mut data, FIXED_COST_ACCRUAL.1, &accrual.code().to_le_bytes());
        let outline = task.outline_level.unwrap_or(if task.uid == 0 { 0 } else { 1 });
        set(&mut data, OUTLINE_LEVEL.1, &(outline as u16).to_le_bytes());
        set(&mut data, DEADLINE.1, &timestamp(task.deadline)?);

        let work = task.work_minutes.unwrap_or(0).max(0);
        let actual_work = task.actual_work_minutes.unwrap_or(0).max(0);
        let cost = task.cost.unwrap_or(0.0);
        let actual_cost = task.actual_cost.unwrap_or(0.0);
        set(&mut data, WORK.1, &work_bytes(work));
        set(&mut data, ACTUAL_WORK.1, &work_bytes(actual_work));
        set(&mut data, REMAINING_WORK.1, &work_bytes((work - actual_work).max(0)));
        set(&mut data, COST.1, &money_bytes(cost));
        set(&mut data, ACTUAL_COST.1, &money_bytes(actual_cost));
        set(&mut data, FIXED_COST.1, &money_bytes(task.fixed_cost.unwrap_or(0.0)));
        set(&mut data, REMAINING_COST.1, &money_bytes((cost - actual_cost).max(0.0)));
        set(&mut data, ACTUAL_START.1, &timestamp(task.actual_start)?);
        set(&mut data, ACTUAL_FINISH.1, &timestamp(task.actual_finish)?);
        set(&mut data, CREATED.1, &timestamp(task.created)?);

        let mut data2 = vec![0u8; FIXED2_WIDTH];
        set(&mut data2, GUID.1, &guid(TASK_KEYS, task.uid));

        let mut row = Row::live(data, data2);
        for (on, bit) in [
            (task.is_summary, SUMMARY_FLAG),
            (task.is_milestone, MILESTONE_FLAG),
            (task.is_marked, MARKED_FLAG),
            (task.is_rollup, ROLLUP_FLAG),
            (task.hide_bar, HIDE_BAR_FLAG),
        ] {
            if on {
                row.meta_bits.push(bit);
            }
        }
        if task.is_manual {
            row.meta2_bits.push(MANUAL_FLAG);
        }
        if !task.is_inactive {
            row.meta2_bits.push(ACTIVE_FLAG);
        }

        let uid = task.uid;
        if let Some(name) = task.name.as_deref().filter(|n| !n.is_empty()) {
            table.values.push((uid, NAME, utf16(name)));
        }
        if let Some(notes) = task.notes.as_deref().filter(|n| !n.is_empty()) {
            table.values.push((uid, NOTES, crate::rtf::encode(notes)));
        }
        if let Some(contact) = task.contact.as_deref().filter(|c| !c.is_empty()) {
            table.values.push((uid, CONTACT, utf16(contact)));
        }

        for (slot, saved) in task.baselines.iter().enumerate() {
            let (Some(saved), Some(fields)) = (saved, baseline(slot)) else { continue };
            if let Some(at) = saved.start {
                table.values.push((uid, fields.start, timestamp(Some(at))?.to_vec()));
            }
            if let Some(at) = saved.finish {
                table.values.push((uid, fields.finish, timestamp(Some(at))?.to_vec()));
            }
            if let Some(minutes) = saved.duration_minutes {
                table.values.push((uid, fields.duration, tenths(minutes)?.to_le_bytes().to_vec()));
                table.values.push((uid, fields.duration_units, DAYS_UNIT.to_le_bytes().to_vec()));
            }
            if let Some(minutes) = saved.work_minutes {
                table.values.push((uid, fields.work, work_bytes(minutes).to_vec()));
            }
            if let Some(amount) = saved.cost {
                table.values.push((uid, fields.cost, money_bytes(amount).to_vec()));
            }
        }

        for (field, value) in &task.custom {
            if let CustomValue::Flag(on) = value {
                if let Some(bit) = custom_flag(field.number).filter(|_| *on) {
                    row.meta_bits.push(bit);
                }
                continue;
            }
            let Some(index) = layout::custom::task(*field) else { continue };
            table.values.push((uid, index, custom_bytes(value)?));
            if let Some((_, units)) = DURATION_UNITS_OF.iter().find(|(of, _)| *of == index) {
                table.values.push((uid, *units, DAYS_UNIT.to_le_bytes().to_vec()));
            }
        }
        table.rows.push(row);
    }
    Ok(table)
}

/// Work as Project stores it: a float in thousandths of a minute.
fn work_bytes(minutes: i64) -> [u8; 8] {
    (minutes as f64 * 1000.0).to_le_bytes()
}

/// Money as Project stores it: a float in hundredths.
fn money_bytes(amount: f64) -> [u8; 8] {
    (amount * 100.0).to_le_bytes()
}

/// A spare field's value as Project stores it.
fn custom_bytes(value: &CustomValue) -> Result<Vec<u8>, MppError> {
    Ok(match value {
        CustomValue::Text(text) => utf16(text),
        CustomValue::Number(number) => number.to_le_bytes().to_vec(),
        CustomValue::Cost(amount) => money_bytes(*amount).to_vec(),
        CustomValue::Duration(minutes) => tenths(*minutes)?.to_le_bytes().to_vec(),
        CustomValue::Date(at) => timestamp(Some(*at))?.to_vec(),
        CustomValue::Flag(on) => u16::from(*on).to_le_bytes().to_vec(),
    })
}

/// The tasks in the order they are written, each with its position, and with
/// Project's own summary row for the whole plan first. That row is made up
/// from the plan's properties when the plan does not carry one.
fn ordered(plan: &Plan) -> Vec<(u32, Task)> {
    let mut rows: Vec<Task> = plan.tasks.clone();
    if !rows.iter().any(|t| t.uid == 0) {
        let start = plan
            .properties
            .start
            .or_else(|| rows.iter().filter_map(|t| t.start).min());
        let finish = plan
            .properties
            .finish
            .or_else(|| rows.iter().filter_map(|t| t.finish).max());
        rows.push(Task {
            uid: 0,
            id: Some(0),
            name: plan.properties.title.clone(),
            outline_level: Some(0),
            is_summary: true,
            start,
            finish,
            ..Default::default()
        });
    }

    // Project's summary row first, then the plan's own order, then the order
    // the tasks were given in. Positions are then renumbered from zero with no
    // gaps, the way Project numbers rows.
    let mut rows: Vec<(usize, Task)> = rows.into_iter().enumerate().collect();
    rows.sort_by_key(|(index, task)| (task.uid != 0, task.id.unwrap_or(u32::MAX), *index));
    rows.into_iter()
        .enumerate()
        .map(|(position, (_, task))| (position as u32, task))
        .collect()
}

// -------------------------------------------------------------- resources

fn resource_table(plan: &Plan) -> Result<Table, MppError> {
    use layout::resource::*;

    let mut map = vec![
        MapEntry::fixed(ID, category::INT, 4),
        MapEntry::fixed(UID, category::INT, 4),
        MapEntry::fixed(MAX_UNITS, category::UNITS, 8),
        MapEntry::fixed(STANDARD_RATE, category::NUMBER, 8),
        MapEntry::fixed(OVERTIME_RATE, category::NUMBER, 8),
        MapEntry::fixed(ACTUAL_COST, category::AMOUNT, 8),
        MapEntry::fixed(COST, category::AMOUNT, 8),
        MapEntry::fixed(COST_PER_USE, category::AMOUNT, 8),
        MapEntry::fixed(ACCRUE_AT, category::SHORT, 2),
        MapEntry::fixed(GUID, category::GUID, 16),
        MapEntry::text(NAME),
        MapEntry::text(INITIALS),
        MapEntry::text(GROUP),
        MapEntry::text(MATERIAL_LABEL),
    ];
    for field in layout::custom::all() {
        if let Some(entry) = layout::custom::resource(field).and_then(|index| MapEntry::custom(field, index)) {
            map.push(entry);
        }
    }
    let mut table = Table {
        keys: RESOURCE_KEYS,
        base: RESOURCE_BASE,
        header_word: 4,
        fixed_width: FIXED_WIDTH,
        fixed2_width: FIXED2_WIDTH,
        meta_width: META_WIDTH,
        meta2_width: META2_WIDTH,
        has_props: true,
        map,
        rows: (0..RESERVED_ROWS).map(|n| Row::reserved(n, FIXED2_WIDTH)).collect(),
        values: Vec::new(),
    };

    // Project keeps an unnamed resource numbered zero ahead of the real ones.
    let unnamed = Resource { max_units: Some(1.0), ..Default::default() };
    let rows = std::iter::once(&unnamed).chain(plan.resources.iter().filter(|r| r.uid != 0));
    for (position, resource) in rows.enumerate() {
        let uid = resource.uid;
        let mut data = vec![0u8; FIXED_WIDTH];
        set(&mut data, ID.1, &(position as u32).to_le_bytes());
        set(&mut data, UID.1, &uid.to_le_bytes());
        set(&mut data, MAX_UNITS.1, &(resource.max_units.unwrap_or(1.0) * 10_000.0).to_le_bytes());
        // Rates are kept as money per hour, not in hundredths.
        set(&mut data, STANDARD_RATE.1, &resource.standard_rate.unwrap_or(0.0).to_le_bytes());
        set(&mut data, OVERTIME_RATE.1, &resource.overtime_rate.unwrap_or(0.0).to_le_bytes());
        set(&mut data, ACTUAL_COST.1, &money_bytes(resource.actual_cost.unwrap_or(0.0)));
        set(&mut data, COST.1, &money_bytes(resource.cost.unwrap_or(0.0)));
        set(&mut data, COST_PER_USE.1, &money_bytes(resource.cost_per_use.unwrap_or(0.0)));
        let accrual = resource.accrue_at.unwrap_or(Accrual::Prorated);
        set(&mut data, ACCRUE_AT.1, &accrual.code().to_le_bytes());
        let mut data2 = vec![0u8; FIXED2_WIDTH];
        set(&mut data2, GUID.1, &guid(RESOURCE_KEYS, uid));
        let mut row = Row::live(data, data2);
        if resource.is_generic {
            row.meta2_bits.push(GENERIC_FLAG);
        }
        table.rows.push(row);

        for (key, text) in [
            (NAME, &resource.name),
            (INITIALS, &resource.initials),
            (GROUP, &resource.group),
            (MATERIAL_LABEL, &resource.material_label),
        ] {
            if let Some(text) = text.as_deref().filter(|t| !t.is_empty()) {
                table.values.push((uid, key, utf16(text)));
            }
        }
        for (field, value) in &resource.custom {
            if let Some(index) = layout::custom::resource(*field) {
                table.values.push((uid, index, custom_bytes(value)?));
            }
        }
    }
    Ok(table)
}

// -------------------------------------------------------------- calendars

/// The plan's calendars, or Project's own default when it has none.
fn calendars(plan: &Plan) -> Vec<Calendar> {
    if plan.calendars.is_empty() {
        vec![Calendar {
            uid: 1,
            name: Some("Standard".into()),
            ..Default::default()
        }]
    } else {
        plan.calendars.clone()
    }
}

fn calendar_table(plan: &Plan) -> Result<Table, MppError> {
    use layout::calendar::*;

    let map = vec![
        MapEntry::fixed(BASE_UID, category::INT, 4),
        MapEntry::fixed(RESOURCE_UID, category::INT, 4),
        MapEntry::fixed(UID, category::INT, 4),
        MapEntry::blob(DATA, 0x00, 0x104A),
        MapEntry::text(NAME),
    ];
    let mut table = Table {
        keys: CALENDAR_KEYS,
        base: CALENDAR_BASE,
        header_word: 4,
        fixed_width: FIXED_WIDTH,
        fixed2_width: FIXED2_WIDTH,
        meta_width: META_WIDTH,
        meta2_width: META2_WIDTH,
        has_props: false,
        map,
        rows: (0..RESERVED_ROWS).map(|n| Row::reserved(n, FIXED2_WIDTH)).collect(),
        values: Vec::new(),
    };

    let reference = |uid: Option<u32>| uid.map(|u| u as i32).unwrap_or(-1);
    for calendar in calendars(plan) {
        let mut data = vec![0u8; FIXED_WIDTH];
        set(&mut data, BASE_UID.1, &reference(calendar.base_uid).to_le_bytes());
        set(&mut data, RESOURCE_UID.1, &reference(calendar.resource_uid).to_le_bytes());
        set(&mut data, UID.1, &calendar.uid.to_le_bytes());
        table.rows.push(Row::live(data, vec![0u8; FIXED2_WIDTH]));

        if let Some(name) = calendar.name.as_deref().filter(|n| !n.is_empty()) {
            table.values.push((calendar.uid, NAME, utf16(name)));
        }
        table
            .values
            .push((calendar.uid, DATA, crate::calendar_data::encode(&calendar)?));
    }
    Ok(table)
}

// ------------------------------------------------------------ assignments

fn booking_table(plan: &Plan) -> Result<Table, MppError> {
    use layout::booking::*;

    let map = vec![
        MapEntry::fixed(UID, category::INT, 4),
        MapEntry::fixed(TASK_UID, category::INT, 4),
        MapEntry::fixed(RESOURCE_UID, category::INT, 4),
        MapEntry::fixed(UNITS, category::UNITS, 8),
        MapEntry::fixed(WORK, category::AMOUNT, 8),
        MapEntry::fixed(ACTUAL_WORK, category::AMOUNT, 8),
        MapEntry::fixed(REMAINING_WORK, category::AMOUNT, 8),
        MapEntry::fixed(START, category::DATE, 4),
        MapEntry::fixed(FINISH, category::DATE, 4),
        MapEntry::fixed(COST, category::AMOUNT, 8),
        MapEntry::fixed(ACTUAL_COST, category::AMOUNT, 8),
        MapEntry::fixed(RATE_TABLE, category::SHORT, 2),
        MapEntry::fixed(GUID, category::GUID, 16),
        MapEntry::blob(NOTES, 0x04, 0xCA),
    ];
    let mut table = Table {
        keys: BOOKING_KEYS,
        base: BOOKING_BASE,
        header_word: 6,
        fixed_width: FIXED_WIDTH,
        fixed2_width: FIXED2_WIDTH,
        meta_width: META_WIDTH,
        meta2_width: META2_WIDTH,
        has_props: true,
        map,
        rows: Vec::new(),
        values: Vec::new(),
    };

    for (index, booking) in plan.bookings.iter().enumerate() {
        let uid = index as u32 + 1;
        let task = plan.tasks.iter().find(|t| t.uid == booking.task_uid);
        let units = booking.units.unwrap_or(1.0);
        let duration = task.and_then(|t| t.duration_minutes).unwrap_or(0).max(0);
        let work = booking
            .work_minutes
            .unwrap_or_else(|| (duration as f64 * units).round() as i64)
            .max(0);
        let actual_work = booking.actual_work_minutes.unwrap_or(0).max(0);

        let mut data = vec![0u8; FIXED_WIDTH];
        set(&mut data, UID.1, &uid.to_le_bytes());
        set(&mut data, TASK_UID.1, &booking.task_uid.to_le_bytes());
        set(&mut data, RESOURCE_UID.1, &booking.resource_uid.to_le_bytes());
        set(&mut data, UNITS.1, &(units * 10_000.0).to_le_bytes());
        set(&mut data, WORK.1, &work_bytes(work));
        set(&mut data, ACTUAL_WORK.1, &work_bytes(actual_work));
        set(&mut data, REMAINING_WORK.1, &work_bytes((work - actual_work).max(0)));
        set(&mut data, START.1, &timestamp(task.and_then(|t| t.start))?);
        set(&mut data, FINISH.1, &timestamp(task.and_then(|t| t.finish))?);
        set(&mut data, COST.1, &money_bytes(booking.cost.unwrap_or(0.0)));
        set(&mut data, ACTUAL_COST.1, &money_bytes(booking.actual_cost.unwrap_or(0.0)));
        set(&mut data, RATE_TABLE.1, &booking.rate_table.unwrap_or(0).min(4).to_le_bytes());
        let mut data2 = vec![0u8; FIXED2_WIDTH];
        set(&mut data2, GUID.1, &guid(BOOKING_KEYS, uid));
        table.rows.push(Row::live(data, data2));

        let notes = booking.notes.as_deref().filter(|n| !n.is_empty()).unwrap_or("");
        table.values.push((uid, NOTES, crate::rtf::encode(notes)));
    }
    Ok(table)
}

// ----------------------------------------------------------- dependencies

fn dependency_table(plan: &Plan) -> Table {
    use layout::dependency::*;

    let map = vec![
        MapEntry::fixed(UID, category::INT, 4),
        MapEntry::fixed(PREDECESSOR, category::INT, 4),
        MapEntry::fixed(SUCCESSOR, category::INT, 4),
        MapEntry::fixed(KIND, category::SHORT, 2),
        MapEntry::fixed(LAG, category::INT, 4),
        MapEntry::fixed(LAG_UNITS, category::SHORT, 2),
    ];
    let mut table = Table {
        keys: DEPENDENCY_KEYS,
        base: DEPENDENCY_BASE,
        header_word: 6,
        fixed_width: FIXED_WIDTH,
        fixed2_width: FIXED2_WIDTH,
        meta_width: META_WIDTH,
        meta2_width: META2_WIDTH,
        has_props: false,
        map,
        rows: Vec::new(),
        values: Vec::new(),
    };

    let links = plan
        .tasks
        .iter()
        .flat_map(|task| task.predecessors.iter().map(move |p| (task.uid, p)));
    for (index, (successor, link)) in links.enumerate() {
        let mut data = vec![0u8; FIXED_WIDTH];
        set(&mut data, UID.1, &(index as u32 + 1).to_le_bytes());
        set(&mut data, PREDECESSOR.1, &link.uid.to_le_bytes());
        set(&mut data, SUCCESSOR.1, &successor.to_le_bytes());
        set(&mut data, KIND.1, &link.kind.code().to_le_bytes());
        // Lag is in tenths of a minute; a lag too long to store is clamped
        // rather than refused, since nothing that long is a real lag.
        let lag = (link.lag_minutes.saturating_mul(10)).clamp(i32::MIN as i64, i32::MAX as i64) as i32;
        set(&mut data, LAG.1, &lag.to_le_bytes());
        set(&mut data, LAG_UNITS.1, &layout::task::DAYS_UNIT.to_le_bytes());
        table.rows.push(Row::live(data, vec![0u8; FIXED2_WIDTH]));
    }
    table
}

// ------------------------------------------------------------- properties

fn project_props(plan: &Plan) -> Result<Vec<Prop>, MppError> {
    let p = &plan.properties;
    let calendar_name = p
        .calendar_name
        .clone()
        .or_else(|| {
            calendars(plan)
                .into_iter()
                .find(|c| c.base_uid.is_none())
                .and_then(|c| c.name)
        })
        .unwrap_or_else(|| "Standard".into());
    let mut props = vec![
        Prop::number(prop::START, &timestamp(p.start)?),
        Prop::number(prop::FINISH, &timestamp(p.finish)?),
        Prop::text(prop::CALENDAR_NAME, &calendar_name),
        Prop::short(prop::DAY_START, 8 * 600),
        Prop::short(prop::DAY_FINISH, 17 * 600),
        Prop::int(prop::MINUTES_PER_DAY, p.minutes_per_day.unwrap_or(480) as u32),
        Prop::int(prop::MINUTES_PER_WEEK, p.minutes_per_week.unwrap_or(2400) as u32),
    ];
    for (key, text) in [
        (prop::TITLE, &p.title),
        (prop::AUTHOR, &p.author),
        (prop::COMPANY, &p.company),
    ] {
        if let Some(text) = text.as_deref().filter(|t| !t.is_empty()) {
            props.push(Prop::text(key, text));
        }
    }
    Ok(props)
}

fn root_props() -> Vec<u8> {
    props_stream(&[
        Prop::text(prop::APP_VERSION, "16,0,0,0"),
        Prop::text(prop::APP_VERSION_SAVED, "16,0,0,0"),
        // The password flag, cleared: the file is not protected.
        Prop::number(prop::PASSWORD_FLAG, &[0]),
        Prop::number(prop::PASSWORD_FLAG_2, &[0]),
    ])
}

/// The `\x01CompObj` stream: a header carrying Project's class identifier,
/// then the application name, the format and the program identifier as
/// length prefixed strings, then an empty Unicode section.
fn comp_obj() -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&[0x01, 0x00, 0xFE, 0xFF, 0x03, 0x0A, 0x00, 0x00]);
    out.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
    out.extend_from_slice(&PROJECT_CLSID.to_bytes_le());
    for text in [APPLICATION, FORMAT, PROGRAM_ID] {
        out.extend_from_slice(&((text.len() + 1) as u32).to_le_bytes());
        out.extend_from_slice(text.as_bytes());
        out.push(0);
    }
    out.extend_from_slice(&0x71B2_39F4u32.to_le_bytes());
    out.extend_from_slice(&[0u8; 12]);
    out
}

// ---------------------------------------------------- OLE property sets

/// Summary information, the properties Windows and Office show for any
/// document: title, author and the application.
fn summary_information(plan: &Plan) -> Vec<u8> {
    const FMTID: uuid::Uuid = uuid::Uuid::from_u128(0xF29F_85E0_4FF9_1068_AB91_0800_2B27_B3D9);
    let p = &plan.properties;
    let mut values = vec![(1u32, Value::Short(1252))];
    if let Some(title) = &p.title {
        values.push((2, Value::Text(title.clone())));
    }
    if let Some(author) = &p.author {
        values.push((4, Value::Text(author.clone())));
    }
    values.push((18, Value::Text("Microsoft Project".into())));
    property_set(FMTID, &values)
}

/// Document summary information, where the company lives.
fn document_summary_information(plan: &Plan) -> Vec<u8> {
    const FMTID: uuid::Uuid = uuid::Uuid::from_u128(0xD5CD_D502_2E9C_101B_9397_0800_2B2C_F9AE);
    let mut values = vec![(1u32, Value::Short(1252))];
    if let Some(company) = &plan.properties.company {
        values.push((15, Value::Text(company.clone())));
    }
    property_set(FMTID, &values)
}

enum Value {
    Short(i16),
    Text(String),
}

/// One property set holding one section, as MS-OLEPS lays it out. Text is
/// written in code page 1252, so a character outside it becomes a question
/// mark here; the project properties keep the full text.
fn property_set(fmtid: uuid::Uuid, values: &[(u32, Value)]) -> Vec<u8> {
    let mut bodies = Vec::new();
    let mut offsets = Vec::new();
    let table_len = 8 + 8 * values.len();
    for (id, value) in values {
        offsets.push((*id, (table_len + bodies.len()) as u32));
        match value {
            Value::Short(v) => {
                bodies.extend_from_slice(&2u32.to_le_bytes());
                bodies.extend_from_slice(&v.to_le_bytes());
                bodies.extend_from_slice(&[0, 0]);
            }
            Value::Text(text) => {
                let mut bytes: Vec<u8> = text
                    .chars()
                    .map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?'))
                    .collect();
                bytes.push(0);
                bodies.extend_from_slice(&0x1Eu32.to_le_bytes());
                bodies.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
                bodies.extend_from_slice(&bytes);
                while !bodies.len().is_multiple_of(4) {
                    bodies.push(0);
                }
            }
        }
    }

    let mut section = Vec::new();
    section.extend_from_slice(&((table_len + bodies.len()) as u32).to_le_bytes());
    section.extend_from_slice(&(values.len() as u32).to_le_bytes());
    for (id, offset) in offsets {
        section.extend_from_slice(&id.to_le_bytes());
        section.extend_from_slice(&offset.to_le_bytes());
    }
    section.extend_from_slice(&bodies);

    let mut out = Vec::new();
    out.extend_from_slice(&0xFFFEu16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0x0002_000Au32.to_le_bytes());
    out.extend_from_slice(&[0u8; 16]);
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&fmtid.to_bytes_le());
    out.extend_from_slice(&48u32.to_le_bytes());
    out.extend_from_slice(&section);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_timestamp_is_written_the_way_it_is_read() {
        let at = chrono::NaiveDate::from_ymd_opt(2025, 11, 4)
            .unwrap()
            .and_hms_opt(8, 0, 0)
            .unwrap();
        // Day 15284 at 08:00 (day 1 is 1984-01-01, day 0 is 1983-12-31).
        let bytes = timestamp(Some(at)).unwrap();
        assert_eq!(u16::from_le_bytes([bytes[0], bytes[1]]), 4800);
        assert_eq!(u16::from_le_bytes([bytes[2], bytes[3]]), 15284);
        assert_eq!(timestamp(None).unwrap(), [0xFF; 4]);
    }

    #[test]
    fn a_date_outside_the_format_is_refused() {
        let early = chrono::NaiveDate::from_ymd_opt(1980, 1, 1)
            .unwrap()
            .and_hms_opt(8, 0, 0)
            .unwrap();
        assert!(timestamp(Some(early)).is_err());
        let late = chrono::NaiveDate::from_ymd_opt(2200, 1, 1)
            .unwrap()
            .and_hms_opt(8, 0, 0)
            .unwrap();
        assert!(timestamp(Some(late)).is_err());
    }

    #[test]
    fn the_properties_stream_header_counts_its_own_length() {
        let stream = props_stream(&[Prop::short(1, 7), Prop::text(2, "abc")]);
        let declared = u32::from_le_bytes(stream[0..4].try_into().unwrap()) as usize;
        assert_eq!(declared, stream.len() - 4);
        let props = crate::blocks::Props::parse(&stream);
        assert_eq!(props.short(1), Some(7));
    }

    #[test]
    fn comp_obj_names_the_format_the_reader_looks_for() {
        let bytes = comp_obj();
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains(FORMAT));
        assert_eq!(&bytes[12..28], &PROJECT_CLSID.to_bytes_le());
    }

    #[test]
    fn generated_file_has_the_presentation_storage_mpxj_requires() {
        let bytes = to_bytes(&Plan::default()).unwrap();
        let file = cfb::CompoundFile::open(Cursor::new(bytes)).unwrap();
        let entries: Vec<(String, bool)> = file
            .walk()
            .map(|entry| (entry.path().to_string_lossy().into_owned(), entry.is_stream()))
            .collect();
        let has = |path: &str, stream: bool| {
            entries.iter().any(|(p, s)| p == path && *s == stream)
        };
        for path in ["/   214", "/   214/CVba"] {
            assert!(has(path, false), "missing storage {path}");
        }
        for path in [
            "/   214/Props",
            "/   214/CV_iew/VarMeta",
            "/   214/CReport/Var2Data",
            "/   214/CGrouping/FixedMeta",
            "/   214/CFilter/FixedData",
            "/   214/CTable/VarMeta",
            "/   214/CEdl/FixedMeta",
            "/   214/CMap/FixedData",
            "/   214/CDrawing/Var2Data",
        ] {
            assert!(has(path, true), "missing stream {path}");
        }
    }

    #[test]
    fn task_resource_and_assignment_props_carry_custom_field_slots() {
        let bytes = to_bytes(&Plan::default()).unwrap();
        for table in [TASKS, RESOURCES, BOOKINGS] {
            let path = format!("{ROOT}/{table}/Props");
            let mut file = cfb::CompoundFile::open(Cursor::new(bytes.clone())).unwrap();
            let mut stream = file.open_stream(&path).unwrap();
            let mut content = Vec::new();
            std::io::Read::read_to_end(&mut stream, &mut content).unwrap();
            let props = crate::blocks::Props::parse(&content);
            assert_eq!(props.bytes(TABLE_CUSTOM_FIELDS).map(|b| b.len()), Some(12), "{table}");
        }
    }
}
