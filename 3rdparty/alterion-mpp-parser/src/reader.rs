//! Turning the raw blocks into a plan.
//!
//! Each table in the file is the same shape: a fixed-width part for numbers and
//! dates, and a variable-width part for text. Which byte of the fixed part
//! holds which field is not constant between versions of Project, so the file
//! carries its own **field map** in the table's properties. This reader reads
//! that map rather than assuming offsets, which is what lets one implementation
//! cope with files from several releases.
//!
//! Where a field cannot be located the value is simply left unset and a note is
//! added to [`Plan::warnings`]. A plan that opens with some columns blank is
//! more use than one that refuses to open at all.

use std::io::{Read, Seek};

use crate::blocks::{
    f64_at, i32_at, u16_at, u32_at, utf16_at, FixedData, FixedMeta, FixedRow, Props, VarData,
    VarMeta,
};
use crate::container::Container;
use crate::layout::{
    self, prop, BOOKINGS, BOOKING_BASE, CALENDARS, DEPENDENCIES, EPOCH_DAY, EPOCH_MONTH,
    EPOCH_YEAR, RESOURCES, RESOURCE_BASE, TASKS, TASK_BASE,
};
use crate::model::{
    Accrual, Baseline, Booking, Calendar, Constraint, CustomField, CustomKind, CustomValue,
    Hyperlink, LinkKind, Plan, Predecessor, Properties, Resource, Task, BASELINE_COUNT,
};
use crate::MppError;

/// Properties keys holding each table's field map. Two are tried because the
/// key moved between releases.
const TASK_MAP_KEYS: [u32; 2] = [131_092, 50_331_668];
const RESOURCE_MAP_KEYS: [u32; 2] = [131_093, 50_331_669];
const BOOKING_MAP_KEYS: [u32; 2] = [131_095, 50_331_671];

/// The value Project writes where there is no date.
const NO_DATE: u16 = 0xFFFF;

/// Read one of Project's timestamps.
///
/// A timestamp is two halves: the time of day in tenths of a minute, then the
/// day number where 1 is 1984-01-01 (day 0 is 1983-12-31). So a task starting
/// at eight in the morning stores 4800, and one finishing at five stores 10200.
fn read_datetime(bytes: &[u8]) -> Option<chrono::NaiveDateTime> {
    let tenths = u16_at(bytes, 0)?;
    let days = u16_at(bytes, 2)?;
    if days == 0 || days == NO_DATE {
        return None;
    }
    let date = chrono::NaiveDate::from_ymd_opt(EPOCH_YEAR, EPOCH_MONTH, EPOCH_DAY)?
        + chrono::Duration::days(days as i64);
    Some(date.and_hms_opt(0, 0, 0)? + chrono::Duration::minutes(tenths as i64 / 10))
}

/// Where a field's value is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Location {
    /// In a record of one of the two fixed-width streams.
    Fixed { block: usize, offset: usize },
    /// In the variable-width stream, under this key.
    Var { key: u16 },
    /// A flag packed into the table's metadata, which is not read here.
    Meta,
}

/// Where each field of a table lives.
///
/// Project serialises this map into the project's properties, which is what
/// allows one reader to cope with files written by different releases: the
/// offsets are not fixed, so they are read rather than assumed.
#[derive(Debug, Default, Clone)]
struct FieldMap {
    fields: std::collections::HashMap<u16, Location>,
    /// How many bytes each fixed field takes, where the map says.
    widths: std::collections::HashMap<u16, usize>,
}

impl FieldMap {
    /// Bytes per entry.
    const ENTRY: usize = 28;
    /// An offset of this value means the field is not in the fixed data.
    const NOT_FIXED: u16 = 65535;
    /// Categories that mark a field as a metadata flag.
    const META_CATEGORIES: [u16; 2] = [0x0B, 0x64];

    fn parse(props: &Props, keys: &[u32], base: u32) -> FieldMap {
        let Some(data) = keys.iter().find_map(|key| props.bytes(*key)) else {
            return FieldMap::default();
        };

        let mut fields = std::collections::HashMap::new();
        let mut widths = std::collections::HashMap::new();
        // Fields are laid out across two fixed streams, one after the other.
        // The entries run in order, so an offset that goes backwards means the
        // list has moved on to the second stream.
        let mut block = 0usize;
        let mut previous = 0u16;
        let mut at = 0usize;

        while at + Self::ENTRY <= data.len() {
            let offset = u16_at(data, at + 4).unwrap_or(Self::NOT_FIXED);
            let type_word = u32_at(data, at + 12).unwrap_or(0);
            let category = u16_at(data, at + 20).unwrap_or(0);
            let width = u16_at(data, at + 22).unwrap_or(0) as usize;
            at += Self::ENTRY;

            // Entries for other tables share the stream; skip them.
            if type_word & 0x7FFF_0000 != base & 0x7FFF_0000 {
                continue;
            }
            let index = (type_word & 0xFFFF) as u16;

            let location = if Self::META_CATEGORIES.contains(&category) {
                Location::Meta
            } else if offset != Self::NOT_FIXED {
                if offset < previous {
                    block += 1;
                }
                previous = offset;
                widths.insert(index, width);
                Location::Fixed {
                    block: block.min(1),
                    offset: offset as usize,
                }
            } else if index != 0 {
                Location::Var { key: index }
            } else {
                continue;
            };

            fields.insert(index, location);
        }

        FieldMap { fields, widths }
    }

    fn width(&self, index: u16) -> Option<usize> {
        self.widths.get(&index).copied()
    }

    fn location(&self, index: u16) -> Option<Location> {
        self.fields.get(&index).copied()
    }

    fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }

    /// Every mapped field, for diagnosing a file whose layout is unexpected.
    fn entries(&self) -> Vec<(u16, Location)> {
        let mut all: Vec<(u16, Location)> =
            self.fields.iter().map(|(k, v)| (*k, *v)).collect();
        all.sort_by_key(|(k, _)| *k);
        all
    }
}

/// Describe a table's field map, for diagnosing an unexpected file.
pub fn describe_task_map<F: Read + Seek>(container: &mut Container<F>) -> Vec<String> {
    let Ok(props) = container.project_props() else {
        return vec!["no project properties".into()];
    };
    FieldMap::parse(&props, &TASK_MAP_KEYS, TASK_BASE)
        .entries()
        .iter()
        .map(|(index, location)| format!("{index} -> {location:?}"))
        .collect()
}

/// The streams that make up one table.
///
/// Fields live in one of *two* fixed-width streams, so both are loaded and the
/// field map says which to look in.
struct Table {
    fixed: [FixedData; 2],
    vars: VarData,
}

fn read_table<F: Read + Seek>(
    container: &mut Container<F>,
    storage: &str,
) -> Result<Table, MppError> {
    let load = |c: &mut Container<F>, meta: &str, data: &str| -> Result<FixedData, MppError> {
        let meta = FixedMeta::parse(&c.stream(&format!("{storage}/{meta}"))?);
        Ok(FixedData::parse(&meta, &c.stream(&format!("{storage}/{data}"))?))
    };

    let first = load(container, "FixedMeta", "FixedData")?;
    // The second stream is not always present.
    let second = load(container, "Fixed2Meta", "Fixed2Data").unwrap_or_default();

    let var_meta = VarMeta::parse(&container.stream(&format!("{storage}/VarMeta"))?);
    let vars = VarData::parse(&var_meta, &container.stream(&format!("{storage}/Var2Data"))?);

    Ok(Table {
        fixed: [first, second],
        vars,
    })
}

impl Table {
    /// The bytes of a field, wherever the map says it lives.
    fn field<'a>(&'a self, map: &FieldMap, id: u32, index: u16) -> Option<&'a [u8]> {
        match map.location(index)? {
            Location::Fixed { block, offset } => {
                let row = self.fixed.get(block)?.row(id)?;
                row.data.get(offset..)
            }
            Location::Var { key } => self.vars.bytes(id, key),
            Location::Meta => None,
        }
    }

    fn i32_field(&self, map: &FieldMap, id: u32, index: u16) -> Option<i32> {
        i32_at(self.field(map, id, index)?, 0)
    }

    fn units_field(&self, map: &FieldMap, id: u32, index: u16) -> Option<f64> {
        units(map, index, self.field(map, id, index)?)
    }

    fn u16_field(&self, map: &FieldMap, id: u32, index: u16) -> Option<u16> {
        u16_at(self.field(map, id, index)?, 0)
    }

    fn date_field(&self, map: &FieldMap, id: u32, index: u16) -> Option<chrono::NaiveDateTime> {
        read_datetime(self.field(map, id, index)?)
    }

    /// The first of several field indices that actually resolves.
    fn any_u16(&self, map: &FieldMap, id: u32, indices: &[u16]) -> Option<u16> {
        indices.iter().find_map(|index| self.u16_field(map, id, *index))
    }

    fn f64_field(&self, map: &FieldMap, id: u32, index: u16) -> Option<f64> {
        f64_at(self.field(map, id, index)?, 0).filter(|v| v.is_finite())
    }

    /// Work, held as a float in thousandths of a minute.
    fn work_field(&self, map: &FieldMap, id: u32, index: u16) -> Option<i64> {
        self.f64_field(map, id, index).map(|v| (v / 1000.0).round() as i64)
    }

    /// Money, held as a float in hundredths.
    fn money_field(&self, map: &FieldMap, id: u32, index: u16) -> Option<f64> {
        self.f64_field(map, id, index).map(|v| v / 100.0)
    }

    /// A span, held in tenths of a minute.
    fn span_field(&self, map: &FieldMap, id: u32, index: u16) -> Option<i64> {
        self.i32_field(map, id, index).map(|v| v as i64 / 10)
    }

    fn text_field(&self, map: &FieldMap, id: u32, index: u16) -> Option<String> {
        utf16_at(self.field(map, id, index)?, 0).filter(|t| !t.is_empty())
    }

    /// Every spare field of a row that holds a value, other than flags.
    fn custom_values(
        &self,
        map: &FieldMap,
        id: u32,
        index_of: fn(CustomField) -> Option<u16>,
    ) -> Vec<(CustomField, CustomValue)> {
        layout::custom::all()
            .filter(|field| field.kind != CustomKind::Flag)
            .filter_map(|field| {
                let bytes = self.field(map, id, index_of(field)?)?;
                Some((field, custom_value(field.kind, bytes)?))
            })
            .collect()
    }
}

/// The two markers Project puts at the front of a spare field's value when it
/// holds a reference into the field's lookup list rather than a value. Lookup
/// lists are not read, so such a value is left out rather than misread.
const LOOKUP_REFERENCES: [u16; 2] = [0x0701, 0x0401];

/// A spare field's value from its bytes.
fn custom_value(kind: CustomKind, bytes: &[u8]) -> Option<CustomValue> {
    if u16_at(bytes, 0).is_some_and(|marker| LOOKUP_REFERENCES.contains(&marker)) {
        return None;
    }
    let number = || f64_at(bytes, 0).filter(|v| v.is_finite());
    Some(match kind {
        CustomKind::Text => CustomValue::Text(utf16_at(bytes, 0).filter(|t| !t.is_empty())?),
        CustomKind::Number => CustomValue::Number(number()?),
        CustomKind::Cost => CustomValue::Cost(number()? / 100.0),
        CustomKind::Duration => CustomValue::Duration(i32_at(bytes, 0)? as i64 / 10),
        CustomKind::Date | CustomKind::Start | CustomKind::Finish => {
            CustomValue::Date(read_datetime(bytes)?)
        }
        // Flags are bits in the metadata, never values.
        CustomKind::Flag => return None,
    })
}

/// A hyperlink's three texts.
///
/// The value opens with twelve bytes, and each text is preceded by twelve
/// more, none of which are needed to read it. This is the layout MPXJ
/// documents; what those bytes mean is not known, which is why hyperlinks are
/// read and never written.
fn read_hyperlink(bytes: &[u8]) -> Option<Hyperlink> {
    let mut at = 12;
    let mut next = || {
        at += 12;
        let text = utf16_at(bytes, at)?;
        at += (text.encode_utf16().count() + 1) * 2;
        Some(text)
    };
    let text = next()?;
    let address = next().unwrap_or_default();
    let sub_address = next().unwrap_or_default();
    let link = Hyperlink { text, address, sub_address };
    (link != Hyperlink::default()).then_some(link)
}

/// A count of units: a float where 10000 is one unit when the map says the
/// field is eight bytes wide, as Project writes it, otherwise a whole
/// percentage.
fn units(map: &FieldMap, index: u16, bytes: &[u8]) -> Option<f64> {
    if map.width(index) == Some(8) {
        f64_at(bytes, 0).map(|v| v / 10_000.0)
    } else {
        i32_at(bytes, 0).map(|v| v as f64 / 100.0)
    }
}

/// A field of the first fixed block, read from a given row rather than looked
/// up by identifier.
fn row_field<'a>(map: &FieldMap, row: &'a FixedRow, index: u16) -> Option<&'a [u8]> {
    match map.location(index)? {
        Location::Fixed { block: 0, offset } => row.data.get(offset..),
        _ => None,
    }
}

/// Read everything out of an open container.
pub fn read_plan<F: Read + Seek>(container: &mut Container<F>) -> Result<Plan, MppError> {
    let mut plan = Plan {
        written_by: container.written_by.clone(),
        ..Plan::default()
    };

    // The field maps for every table are serialised into the project's own
    // properties, not into each table's.
    let project_props = container.project_props()?;
    plan.properties = read_properties(&project_props);

    if !container.has(TASKS) {
        return Err(MppError::MissingStream(TASKS.into()));
    }
    let tasks = read_table(container, TASKS)?;
    let map = FieldMap::parse(&project_props, &TASK_MAP_KEYS, TASK_BASE);
    if map.is_empty() {
        plan.warnings.push(
            "This file does not carry a field map, so only names and the outline order              could be read. Dates and durations will be recalculated from the links."
                .into(),
        );
    }
    plan.tasks = read_tasks(&tasks, &map);
    apply_task_flags(container, &mut plan.tasks);

    // Dependencies live in their own table, keyed by task identifier.
    if container.has(DEPENDENCIES) {
        let version = container.application_version();
        match read_table(container, DEPENDENCIES) {
            Ok(table) => attach_dependencies(&mut plan.tasks, &table, version),
            Err(e) => plan
                .warnings
                .push(format!("Dependencies could not be read: {e}")),
        }
    }

    if container.has(CALENDARS) {
        match read_calendars(container) {
            Ok(calendars) => plan.calendars = calendars,
            Err(e) => plan.warnings.push(format!("Calendars could not be read: {e}")),
        }
    }

    if container.has(RESOURCES) {
        match read_table(container, RESOURCES) {
            Ok(table) => {
                let map = FieldMap::parse(&project_props, &RESOURCE_MAP_KEYS, RESOURCE_BASE);
                plan.resources = read_resources(&table, &map);
                apply_resource_flags(container, &mut plan.resources);
                for resource in &mut plan.resources {
                    resource.calendar_uid = plan
                        .calendars
                        .iter()
                        .find(|c| c.resource_uid == Some(resource.uid))
                        .map(|c| c.uid);
                }
            }
            Err(e) => plan.warnings.push(format!("Resources could not be read: {e}")),
        }
    }

    if container.has(BOOKINGS) {
        match read_table(container, BOOKINGS) {
            Ok(table) => {
                let map = FieldMap::parse(&project_props, &BOOKING_MAP_KEYS, BOOKING_BASE);
                plan.bookings = read_bookings(&table, &map);
            }
            Err(e) => plan.warnings.push(format!("Assignments could not be read: {e}")),
        }
    }

    Ok(plan)
}

// ------------------------------------------------------------- properties

/// The plan's own settings, from the project properties.
///
/// Text is UTF-16 with a terminator, dates are the same timestamps the tables
/// use, and the working time settings are whole minutes.
fn read_properties(props: &Props) -> Properties {
    let text = |key: u32| {
        props
            .bytes(key)
            .and_then(|bytes| utf16_at(bytes, 0))
            .filter(|t| !t.is_empty())
    };
    let date = |key: u32| props.bytes(key).and_then(read_datetime);
    let minutes = |key: u32| props.int(key).filter(|v| *v > 0).map(i64::from);
    Properties {
        title: text(prop::TITLE),
        author: text(prop::AUTHOR),
        company: text(prop::COMPANY),
        start: date(prop::START),
        finish: date(prop::FINISH),
        minutes_per_day: minutes(prop::MINUTES_PER_DAY),
        minutes_per_week: minutes(prop::MINUTES_PER_WEEK),
        calendar_name: text(prop::CALENDAR_NAME),
    }
}

// ------------------------------------------------------------------ tasks

/// Field indices used by the task table.
mod task_field {
    pub const NOTES: u16 = 15;
    pub const CONSTRAINT_TYPE: u16 = 17;
    pub const CONSTRAINT_DATE: u16 = 18;
    pub const DURATION: u16 = 29;
    pub const PERCENT_COMPLETE: u16 = 32;
    pub const START: u16 = 35;
    pub const FINISH: u16 = 36;
    /// Files disagree on which index carries the outline level, so both are
    /// tried in turn.
    pub const OUTLINE_LEVEL: [u16; 2] = [249, 85];
    pub const DEADLINE: u16 = 437;
}

/// A task's name is kept under key 14. Key 6 is where the name turns up when
/// the variable index is read in its older, shifted layout.
const VAR_NAME: [u16; 2] = [layout::task::NAME, 6];

fn read_tasks(table: &Table, map: &FieldMap) -> Vec<Task> {
    table.fixed[0]
        .rows
        .iter()
        // A task the user deleted stays in the stream with its metadata flag
        // set, the same as a deleted dependency. Nothing else is left of it:
        // no name, no dates, no variable data at all, and its position is one
        // already taken by a row that still exists. Keeping them turns up as a
        // run of blank rows part way down the plan.
        .filter(|row| row.flag == 0)
        .map(|row| {
            let uid = row.id;

            // Durations are held in tenths of a minute.
            let duration_minutes = table
                .i32_field(map, uid, task_field::DURATION)
                .map(|raw| (raw as i64 / 10).max(0));

            let name = VAR_NAME.iter().find_map(|key| table.vars.text(uid, *key));
            let notes = table.vars.bytes(uid, task_field::NOTES).and_then(notes_text);

            let constraint = table
                .u16_field(map, uid, task_field::CONSTRAINT_TYPE)
                .map(Constraint::from_code);

            Task {
                uid,
                id: row.position,
                name,
                notes,
                outline_level: table
                    .any_u16(map, uid, &task_field::OUTLINE_LEVEL)
                    .map(|v| v as u32),
                is_summary: false,
                is_milestone: duration_minutes == Some(0),
                start: table.date_field(map, uid, task_field::START),
                finish: table.date_field(map, uid, task_field::FINISH),
                duration_minutes,
                percent_complete: table
                    .u16_field(map, uid, task_field::PERCENT_COMPLETE)
                    .map(|v| v.min(100) as u8),
                constraint,
                constraint_date: table.date_field(map, uid, task_field::CONSTRAINT_DATE),
                deadline: table.date_field(map, uid, task_field::DEADLINE),
                predecessors: Vec::new(),
                is_manual: false,
                is_inactive: false,
                is_marked: false,
                is_rollup: false,
                hide_bar: false,
                work_minutes: table.work_field(map, uid, layout::task::WORK.0),
                actual_work_minutes: table.work_field(map, uid, layout::task::ACTUAL_WORK.0),
                cost: table.money_field(map, uid, layout::task::COST.0),
                actual_cost: table.money_field(map, uid, layout::task::ACTUAL_COST.0),
                fixed_cost: table.money_field(map, uid, layout::task::FIXED_COST.0),
                fixed_cost_accrual: table
                    .u16_field(map, uid, layout::task::FIXED_COST_ACCRUAL.0)
                    .and_then(Accrual::from_code),
                actual_start: table.date_field(map, uid, layout::task::ACTUAL_START.0),
                actual_finish: table.date_field(map, uid, layout::task::ACTUAL_FINISH.0),
                created: table.date_field(map, uid, layout::task::CREATED.0),
                contact: table.text_field(map, uid, layout::task::CONTACT),
                hyperlink: table
                    .vars
                    .bytes(uid, layout::task::HYPERLINK)
                    .and_then(read_hyperlink),
                baselines: read_baselines(table, map, uid),
                custom: table.custom_values(map, uid, layout::custom::task),
            }
        })
        .collect()
}

/// A task's eleven baselines, each left empty when nothing of it was saved.
fn read_baselines(table: &Table, map: &FieldMap, uid: u32) -> [Option<Baseline>; BASELINE_COUNT] {
    std::array::from_fn(|slot| {
        let fields = layout::task::baseline(slot)?;
        let baseline = Baseline {
            start: table.date_field(map, uid, fields.start),
            finish: table.date_field(map, uid, fields.finish),
            duration_minutes: table.span_field(map, uid, fields.duration),
            work_minutes: table.work_field(map, uid, fields.work),
            cost: table.money_field(map, uid, fields.cost),
        };
        // Project writes zeros into the baseline fields of a task that was
        // never baselined, so a baseline counts only when it has a date or a
        // figure other than zero.
        let saved = baseline.start.is_some()
            || baseline.finish.is_some()
            || baseline.duration_minutes.is_some_and(|v| v != 0)
            || baseline.work_minutes.is_some_and(|v| v != 0)
            || baseline.cost.is_some_and(|v| v != 0.0);
        saved.then_some(baseline)
    })
}

/// Notes, which Project keeps as RTF and older files as plain text.
fn notes_text(bytes: &[u8]) -> Option<String> {
    let text = if crate::rtf::is_rtf(bytes) {
        crate::rtf::decode(bytes)
    } else {
        utf16_at(bytes, 0)?
    };
    (!text.trim().is_empty()).then_some(text)
}

/// Set the yes or no fields kept as bits in each task's metadata items.
///
/// Whether a task is a summary or a milestone sits in its `FixedMeta` item,
/// whether it is scheduled by hand in its `Fixed2Meta` item. The items are
/// matched to tasks through the identifier in the record each one points at.
/// A file whose items are too narrow to hold the bits keeps what was worked
/// out from the fields.
fn apply_task_flags<F: Read + Seek>(container: &mut Container<F>, tasks: &mut [Task]) {
    use layout::task::{
        custom_flag, ACTIVE_FLAG, HIDE_BAR_FLAG, MANUAL_FLAG, MARKED_FLAG, MILESTONE_FLAG,
        ROLLUP_FLAG, SUMMARY_FLAG,
    };

    let path = |name: &str| format!("{TASKS}/{name}");
    let (Ok(meta), Ok(data)) = (
        container.stream(&path("FixedMeta")),
        container.stream(&path("FixedData")),
    ) else {
        return;
    };
    let meta2 = container.stream(&path("Fixed2Meta")).unwrap_or_default();
    let items = FixedMeta::items(&meta);
    let items2 = FixedMeta::items(&meta2);
    let bit = |item: &[u8], (byte, shift): (usize, u8)| item.get(byte).map(|b| (b >> shift) & 1 == 1);

    // Project sets the active bit on every task that is active. Files written
    // by earlier releases of this crate never set it at all, and reading
    // those as a plan of nothing but inactive tasks would be wrong, so the
    // bit only counts when at least one row carries it.
    let actives_marked = items2.iter().any(|item| bit(item, ACTIVE_FLAG) == Some(true));

    for (index, item) in items.iter().enumerate() {
        if u16_at(item, 0) != Some(0) || item.len() <= SUMMARY_FLAG.0 {
            continue;
        }
        let Some(uid) = u32_at(item, 4).and_then(|offset| u32_at(&data, offset as usize + 4))
        else {
            continue;
        };
        let Some(task) = tasks.iter_mut().find(|t| t.uid == uid) else {
            continue;
        };
        task.is_summary = bit(item, SUMMARY_FLAG).unwrap_or(false);
        task.is_milestone = bit(item, MILESTONE_FLAG).unwrap_or(task.is_milestone);
        task.is_marked = bit(item, MARKED_FLAG).unwrap_or(false);
        task.is_rollup = bit(item, ROLLUP_FLAG).unwrap_or(false);
        task.hide_bar = bit(item, HIDE_BAR_FLAG).unwrap_or(false);
        for number in 1..=CustomKind::Flag.count() {
            if let Some(true) = custom_flag(number).and_then(|at| bit(item, at)) {
                task.custom
                    .push((CustomField { kind: CustomKind::Flag, number }, CustomValue::Flag(true)));
            }
        }
        let item2 = items2.get(index);
        task.is_manual = item2.and_then(|item2| bit(item2, MANUAL_FLAG)).unwrap_or(false);
        task.is_inactive =
            actives_marked && item2.and_then(|item2| bit(item2, ACTIVE_FLAG)) == Some(false);
    }
}

// -------------------------------------------------------------- calendars

/// Read the calendar table.
///
/// A record is three identifiers: the base calendar it derives from, the
/// resource it belongs to, and its own, with -1 for "none". Its name and
/// working time are in the variable data. The records cannot go through
/// `FixedData`, which reads a row's position from its first word, because here
/// that word is the base calendar and is -1 for every base calendar.
fn read_calendars<F: Read + Seek>(container: &mut Container<F>) -> Result<Vec<Calendar>, MppError> {
    use layout::calendar::{BASE_UID, DATA, NAME, RESOURCE_UID, UID};

    let path = |name: &str| format!("{CALENDARS}/{name}");
    let meta = container.stream(&path("FixedMeta"))?;
    let data = container.stream(&path("FixedData"))?;
    let var_meta = VarMeta::parse(&container.stream(&path("VarMeta"))?);
    let vars = VarData::parse(&var_meta, &container.stream(&path("Var2Data"))?);
    let reference = |value: i32| u32::try_from(value).ok();

    Ok(FixedMeta::items(&meta)
        .iter()
        .filter(|item| u16_at(item, 0) == Some(0))
        .filter_map(|item| {
            let record = data.get(u32_at(item, 4)? as usize..)?;
            let uid = u32_at(record, UID.1)?;
            let time = crate::calendar_data::decode(vars.bytes(uid, DATA).unwrap_or_default());
            Some(Calendar {
                uid,
                name: vars.text(uid, NAME),
                base_uid: reference(i32_at(record, BASE_UID.1)?),
                resource_uid: reference(i32_at(record, RESOURCE_UID.1)?),
                days: time.days,
                exceptions: time.exceptions,
                work_weeks: time.work_weeks,
            })
        })
        .collect())
}

// ----------------------------------------------------------- dependencies

/// Read the dependency table and hang each link off its successor.
///
/// A record is twenty bytes: its own identifier, the predecessor, the
/// successor, the kind of link, and the lag. Lag is held in tenths of a
/// minute, the same as a duration.
///
/// Where the lag sits moved between releases, so the version that wrote the
/// file decides which pair of offsets to read.
fn attach_dependencies(tasks: &mut [Task], table: &Table, version: u32) {
    /// Offsets within a dependency record.
    const PREDECESSOR: usize = 4;
    const SUCCESSOR: usize = 8;
    const KIND: usize = 12;

    let lag_at = if version > 14 { 14 } else { 16 };

    for row in &table.fixed[0].rows {
        // A link the user deleted stays in the stream; its flag word says so.
        if row.flag != 0 {
            continue;
        }
        let data = &row.data;
        let (Some(predecessor), Some(successor)) =
            (u32_at(data, PREDECESSOR), u32_at(data, SUCCESSOR))
        else {
            continue;
        };
        // A record pointing at nothing, or at itself, is not a dependency.
        if predecessor == 0 || successor == 0 || predecessor == successor {
            continue;
        }
        let Some(task) = tasks.iter_mut().find(|t| t.uid == successor) else {
            continue;
        };
        if task.predecessors.iter().any(|p| p.uid == predecessor) {
            continue;
        }

        task.predecessors.push(Predecessor {
            uid: predecessor,
            kind: LinkKind::from_code(u16_at(data, KIND).unwrap_or(1)),
            lag_minutes: i32_at(data, lag_at).map(|v| v as i64 / 10).unwrap_or(0),
        });
    }
}

// -------------------------------------------------------------- resources

fn read_resources(table: &Table, map: &FieldMap) -> Vec<Resource> {
    /// A resource's name is kept under key 1 in current files and under key
    /// 739 in older/synthetic layouts (initials live under key 2).
    use layout::resource::{
        ACCRUE_AT, ACTUAL_COST, COST, COST_PER_USE, GROUP, HYPERLINK, INITIALS, MATERIAL_LABEL,
        MAX_UNITS, NAME, OVERTIME_RATE, STANDARD_RATE,
    };

    const VAR_NAME: [u16; 2] = [739, NAME];

    table.fixed[0]
        .rows
        .iter()
        // Deleted resources linger the same way deleted tasks do.
        .filter(|row| row.flag == 0)
        .map(|row| Resource {
            uid: row.id,
            name: VAR_NAME.iter().find_map(|key| table.vars.text(row.id, *key)),
            initials: table.vars.text(row.id, INITIALS),
            group: table.vars.text(row.id, GROUP),
            standard_rate: table.f64_field(map, row.id, STANDARD_RATE.0),
            max_units: table
                .units_field(map, row.id, MAX_UNITS.0)
                .filter(|v| *v > 0.0),
            calendar_uid: None,
            overtime_rate: table.f64_field(map, row.id, OVERTIME_RATE.0),
            cost_per_use: table.money_field(map, row.id, COST_PER_USE.0),
            accrue_at: table.u16_field(map, row.id, ACCRUE_AT.0).and_then(Accrual::from_code),
            cost: table.money_field(map, row.id, COST.0),
            actual_cost: table.money_field(map, row.id, ACTUAL_COST.0),
            material_label: table.text_field(map, row.id, MATERIAL_LABEL),
            is_generic: false,
            hyperlink: table.vars.bytes(row.id, HYPERLINK).and_then(read_hyperlink),
            custom: table.custom_values(map, row.id, layout::custom::resource),
        })
        .filter(|r| r.name.is_some())
        .collect()
}

/// Set the generic flag, kept as a bit in each resource's `Fixed2Meta` item
/// and matched to its resource the same way a task's flags are.
fn apply_resource_flags<F: Read + Seek>(container: &mut Container<F>, resources: &mut [Resource]) {
    use layout::resource::GENERIC_FLAG;

    let path = |name: &str| format!("{RESOURCES}/{name}");
    let (Ok(meta2), Ok(data)) = (
        container.stream(&path("Fixed2Meta")),
        container.stream(&path("FixedData")),
    ) else {
        return;
    };
    let meta = container.stream(&path("FixedMeta")).unwrap_or_default();
    let items = FixedMeta::items(&meta);
    for (index, item2) in FixedMeta::items(&meta2).iter().enumerate() {
        let Some(item) = items.get(index).filter(|item| u16_at(item, 0) == Some(0)) else {
            continue;
        };
        let Some(uid) = u32_at(item, 4).and_then(|offset| u32_at(&data, offset as usize + 4))
        else {
            continue;
        };
        if let Some(resource) = resources.iter_mut().find(|r| r.uid == uid) {
            resource.is_generic = item2
                .get(GENERIC_FLAG.0)
                .is_some_and(|b| (b >> GENERIC_FLAG.1) & 1 == 1);
        }
    }
}

// --------------------------------------------------------------- bookings

fn read_bookings(table: &Table, map: &FieldMap) -> Vec<Booking> {
    use layout::booking::{
        ACTUAL_COST, ACTUAL_WORK, COST, NOTES, RATE_TABLE, RESOURCE_UID, TASK_UID, UID, UNITS,
        WORK,
    };
    let f64_of = |row: &FixedRow, index: u16| {
        row_field(map, row, index)
            .and_then(|bytes| f64_at(bytes, 0))
            .filter(|v| v.is_finite())
    };
    let work = |row: &FixedRow, index: u16| f64_of(row, index).map(|v| (v / 1000.0).round() as i64);
    let money = |row: &FixedRow, index: u16| f64_of(row, index).map(|v| v / 100.0);

    // An assignment record opens with its own identifier and then its task's,
    // and it is the second word that `FixedData` keys rows by. Two assignments
    // on one task share it, so each row is read from its own bytes rather than
    // looked up by that key.
    table.fixed[0]
        .rows
        .iter()
        // As do deleted assignments.
        .filter(|row| row.flag == 0)
        .filter_map(|row| {
            let task_uid = i32_at(row_field(map, row, TASK_UID.0)?, 0)? as u32;
            let resource_uid = i32_at(row_field(map, row, RESOURCE_UID.0)?, 0)? as u32;
            // The variable data is keyed by the assignment's own identifier.
            let uid = row_field(map, row, UID.0).and_then(|bytes| u32_at(bytes, 0));
            let notes = uid
                .and_then(|uid| table.vars.bytes(uid, NOTES))
                .and_then(notes_text);
            Some(Booking {
                task_uid,
                resource_uid,
                units: row_field(map, row, UNITS.0)
                    .and_then(|bytes| units(map, UNITS.0, bytes))
                    .filter(|v| *v > 0.0),
                work_minutes: work(row, WORK.0),
                actual_work_minutes: work(row, ACTUAL_WORK.0),
                cost: money(row, COST.0),
                actual_cost: money(row, ACTUAL_COST.0),
                rate_table: row_field(map, row, RATE_TABLE.0)
                    .and_then(|bytes| u16_at(bytes, 0))
                    .filter(|table| *table < 5),
                notes,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A timestamp as Project writes it: tenths of a minute, then days.
    fn stamp(tenths: u16, days: u16) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(&tenths.to_le_bytes());
        b.extend_from_slice(&days.to_le_bytes());
        b
    }

    #[test]
    fn a_timestamp_is_a_time_of_day_and_a_day_count() {
        // 4800 tenths of a minute is 480 minutes, so eight in the morning.
        let at = read_datetime(&stamp(4800, 1)).unwrap();
        assert_eq!(at.date(), chrono::NaiveDate::from_ymd_opt(1984, 1, 1).unwrap());
        assert_eq!(at.time(), chrono::NaiveTime::from_hms_opt(8, 0, 0).unwrap());

        // 10200 is 1020 minutes, so five in the afternoon.
        let at = read_datetime(&stamp(10200, 1)).unwrap();
        assert_eq!(at.time(), chrono::NaiveTime::from_hms_opt(17, 0, 0).unwrap());
    }

    #[test]
    fn a_real_start_date_decodes_to_the_day_it_should() {
        // Taken from a plan written by Project 2016: day 15283 at 08:00.
        let at = read_datetime(&stamp(4800, 15283)).unwrap();
        assert_eq!(
            at.format("%Y-%m-%d %H:%M").to_string(),
            "2025-11-03 08:00"
        );
    }

    #[test]
    fn the_absent_date_sentinels_yield_nothing() {
        assert!(read_datetime(&stamp(0, 0)).is_none());
        assert!(read_datetime(&stamp(4800, 0xFFFF)).is_none());
        assert!(read_datetime(&[]).is_none());
        assert!(read_datetime(&[0, 0]).is_none(), "a truncated value is not a date");
    }

    #[test]
    fn a_field_map_without_entries_reports_itself_empty() {
        assert!(FieldMap::parse(&Props::default(), &TASK_MAP_KEYS, TASK_BASE).is_empty());
    }

    /// One 28 byte field map entry.
    fn map_entry(offset: u16, type_word: u32, category: u16) -> Vec<u8> {
        let mut e = vec![0u8; 28];
        e[4..6].copy_from_slice(&offset.to_le_bytes());
        e[12..16].copy_from_slice(&type_word.to_le_bytes());
        e[20..22].copy_from_slice(&category.to_le_bytes());
        e
    }

    /// Wrap field map bytes in a properties stream under the task map key.
    fn map_props(entries: &[u8]) -> Props {
        let mut stream = vec![0u8; 16];
        stream[12..14].copy_from_slice(&1u16.to_le_bytes());
        stream.extend_from_slice(&(entries.len() as u32).to_le_bytes());
        stream.extend_from_slice(&TASK_MAP_KEYS[0].to_le_bytes());
        stream.extend_from_slice(&0u32.to_le_bytes());
        stream.extend_from_slice(entries);
        Props::parse(&stream)
    }

    #[test]
    fn a_field_map_places_fields_in_fixed_or_variable_data() {
        let mut entries = Vec::new();
        // Field 29 at offset 84 of the fixed data.
        entries.extend_from_slice(&map_entry(84, TASK_BASE | 29, 0));
        // Field 6 has the sentinel offset, so it lives in the variable data.
        entries.extend_from_slice(&map_entry(FieldMap::NOT_FIXED, TASK_BASE | 6, 0));
        // Field 19 is a flag in the metadata.
        entries.extend_from_slice(&map_entry(10, TASK_BASE | 19, 0x0B));

        let map = FieldMap::parse(&map_props(&entries), &TASK_MAP_KEYS, TASK_BASE);
        assert_eq!(map.location(29), Some(Location::Fixed { block: 0, offset: 84 }));
        assert_eq!(map.location(6), Some(Location::Var { key: 6 }));
        assert_eq!(map.location(19), Some(Location::Meta));
    }

    #[test]
    fn entries_belonging_to_another_table_are_ignored() {
        let mut entries = Vec::new();
        entries.extend_from_slice(&map_entry(84, TASK_BASE | 29, 0));
        // A resource field sharing the same stream.
        entries.extend_from_slice(&map_entry(12, RESOURCE_BASE | 29, 0));

        let map = FieldMap::parse(&map_props(&entries), &TASK_MAP_KEYS, TASK_BASE);
        assert_eq!(
            map.location(29),
            Some(Location::Fixed { block: 0, offset: 84 }),
            "the task entry must win, not the resource one"
        );
    }

    #[test]
    fn an_offset_that_goes_backwards_moves_on_to_the_second_block() {
        // Offsets climb through the first stream, then restart in the second.
        let mut entries = Vec::new();
        entries.extend_from_slice(&map_entry(84, TASK_BASE | 29, 0));
        entries.extend_from_slice(&map_entry(96, TASK_BASE | 35, 0));
        entries.extend_from_slice(&map_entry(50, TASK_BASE | 1283, 0));

        let map = FieldMap::parse(&map_props(&entries), &TASK_MAP_KEYS, TASK_BASE);
        assert_eq!(map.location(35), Some(Location::Fixed { block: 0, offset: 96 }));
        assert_eq!(
            map.location(1283),
            Some(Location::Fixed { block: 1, offset: 50 }),
            "a smaller offset means the list has moved to the second stream"
        );
    }

    /// Build a dependency table from `(predecessor, successor, kind, lag)`
    /// tuples, laid out the way `TBkndCons` lays them out.
    fn dependencies(links: &[(u32, u32, u16, i32)], lag_at: usize) -> Table {
        let rows = links
            .iter()
            .enumerate()
            .map(|(index, &(pred, succ, kind, lag))| {
                let mut data = vec![0u8; 20];
                data[0..4].copy_from_slice(&(index as u32 + 1).to_le_bytes());
                data[4..8].copy_from_slice(&pred.to_le_bytes());
                data[8..12].copy_from_slice(&succ.to_le_bytes());
                data[12..14].copy_from_slice(&kind.to_le_bytes());
                data[lag_at..lag_at + 4].copy_from_slice(&lag.to_le_bytes());
                FixedRow {
                    id: pred,
                    position: Some(index as u32),
                    flag: 0,
                    data,
                }
            })
            .collect();

        Table {
            fixed: [FixedData { rows }, FixedData::default()],
            vars: VarData::default(),
        }
    }

    #[test]
    fn dependencies_are_attached_with_their_lag_in_minutes() {
        let mut tasks = vec![
            Task { uid: 1, ..Default::default() },
            Task { uid: 2, ..Default::default() },
        ];
        // Task 2 follows task 1, finish to start, with a day of lag. Lag is
        // held in tenths of a minute, so a 480 minute day is 4800.
        attach_dependencies(&mut tasks, &dependencies(&[(1, 2, 1, 4800)], 14), 15);

        assert_eq!(tasks[1].predecessors.len(), 1);
        assert_eq!(tasks[1].predecessors[0].uid, 1);
        assert_eq!(tasks[1].predecessors[0].kind, LinkKind::FinishToStart);
        assert_eq!(tasks[1].predecessors[0].lag_minutes, 480);
    }

    #[test]
    fn the_lag_moves_with_the_version_that_wrote_the_file() {
        // Project 2010 keeps the lag four bytes further along than the
        // releases after it, so reading one layout as the other invents lag
        // out of whatever happens to sit at the offset.
        let mut tasks = vec![
            Task { uid: 1, ..Default::default() },
            Task { uid: 2, ..Default::default() },
        ];
        attach_dependencies(&mut tasks, &dependencies(&[(1, 2, 1, 4800)], 16), 14);
        assert_eq!(tasks[1].predecessors[0].lag_minutes, 480);
    }

    #[test]
    fn a_dependency_naming_an_unknown_task_is_ignored() {
        let mut tasks = vec![Task { uid: 1, ..Default::default() }];
        attach_dependencies(&mut tasks, &dependencies(&[(1, 99, 1, 0)], 14), 15);
        assert!(tasks[0].predecessors.is_empty());
    }

    #[test]
    fn a_deleted_task_is_left_out() {
        // A deleted row keeps its record but loses everything else: no name, no
        // dates, and a position already taken by a row that still exists. Kept,
        // they show up as a run of blank rows part way down the plan.
        let mut rows = Vec::new();
        for (id, flag) in [(1u32, 0u16), (2, 2), (3, 0)] {
            let mut data = vec![0u8; 8];
            data[0..4].copy_from_slice(&id.to_le_bytes());
            data[4..8].copy_from_slice(&id.to_le_bytes());
            rows.push(FixedRow {
                id,
                position: Some(id),
                flag,
                data,
            });
        }
        let table = Table {
            fixed: [FixedData { rows }, FixedData::default()],
            vars: VarData::default(),
        };

        let tasks = read_tasks(&table, &FieldMap::default());
        assert_eq!(tasks.len(), 2, "the deleted row must not become a task");
        assert_eq!(tasks.iter().map(|t| t.uid).collect::<Vec<_>>(), vec![1, 3]);
    }

    #[test]
    fn a_deleted_dependency_is_left_out() {
        let mut tasks = vec![
            Task { uid: 1, ..Default::default() },
            Task { uid: 2, ..Default::default() },
        ];
        let mut table = dependencies(&[(1, 2, 1, 0)], 14);
        table.fixed[0].rows[0].flag = 1;
        attach_dependencies(&mut tasks, &table, 15);
        assert!(
            tasks[1].predecessors.is_empty(),
            "a link the user deleted is still in the stream, and must stay out"
        );
    }
}
