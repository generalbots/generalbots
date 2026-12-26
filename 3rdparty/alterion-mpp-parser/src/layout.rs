//! Where things sit in an MPP14 file, shared by the reader and the writer.
//!
//! Every number here was read off a file written by Project 2016. Where the
//! meaning of a value was established it is named; where a value is only known
//! to be what Project writes, the comment says so.

/// Storage holding the project data.
pub const ROOT: &str = "/   114";
/// The root properties stream. Project names it after the generation number
/// without the leading digit of the storage name.
pub const ROOT_PROPS: &str = "/Props14";

/// Storages holding each table.
pub const TASKS: &str = "TBkndTask";
pub const RESOURCES: &str = "TBkndRsc";
pub const CALENDARS: &str = "TBkndCal";
pub const BOOKINGS: &str = "TBkndAssn";
pub const DEPENDENCIES: &str = "TBkndCons";

/// Tables Project 2016 writes that this crate writes empty: outline codes,
/// labels, attachments, conversations and checklist items.
pub const EMPTY_TABLES: [&str; 6] = [
    "TBkndOutlCode",
    "TBkndAttachment",
    "TBkndConversation",
    "TBkndChecklistItem",
    "TBkndLabel",
    "TBkndLabelAssociation",
];

/// The upper half of a field's type word says which table it belongs to.
pub const TASK_BASE: u32 = 0x0B40_0000;
pub const RESOURCE_BASE: u32 = 0x0C40_0000;
pub const CALENDAR_BASE: u32 = 0x0D40_0000;
pub const BOOKING_BASE: u32 = 0x0F40_0000;
pub const DEPENDENCY_BASE: u32 = 0x0E40_0000;

/// Every structure stream opens with this word.
pub const MAGIC: u32 = 0xFADF_ADBA;

/// Dates are counted in days from here (day 0 is 1983-12-31, so day 1 is
/// 1984-01-01; Microsoft Project stores the day number this way).
pub const EPOCH_YEAR: i32 = 1983;
pub const EPOCH_MONTH: u32 = 12;
pub const EPOCH_DAY: u32 = 31;
/// The value Project writes where there is no date.
pub const NO_DATE: u32 = 0xFFFF_FFFF;

/// One table's position in the project properties. Project numbers its
/// tables, and keeps per table bookkeeping under keys built from that number.
#[derive(Debug, Clone, Copy)]
pub struct TableKeys {
    /// The table's number: tasks are 1, resources 2, calendars 3,
    /// assignments 4, dependencies 5.
    pub number: u32,
}

impl TableKeys {
    /// The field map Project 2010 introduced.
    pub fn map(self) -> u32 {
        0x0002_0013 + self.number
    }
    /// A second field map under an older key. Project writes a shorter one
    /// here; this crate writes the same entries under both keys.
    pub fn map_legacy(self) -> u32 {
        0x0300_0013 + self.number
    }
    /// Number of records in `FixedMeta`, reserved rows included.
    pub fn record_count(self) -> u32 {
        0x0100_0000 + self.number
    }
    /// Length of `Var2Data`.
    pub fn var_size(self) -> u32 {
        0x0001_0000 + self.number
    }
    /// Entries in the legacy field map.
    pub fn legacy_map_entries(self) -> u32 {
        0x0400_0000 + self.number
    }
    /// Width of one `FixedData` record.
    pub fn fixed_width(self) -> u32 {
        0x0040_0000 + self.number
    }
    /// Entries in the field map.
    pub fn map_entries(self) -> u32 {
        0x0003_0000 + self.number
    }
    /// Width of one `Fixed2Data` record.
    pub fn fixed2_width(self) -> u32 {
        0x0004_0000 + self.number
    }
    /// Always one in the files seen.
    pub fn marker(self) -> u32 {
        0x0005_0000 + self.number
    }
}

pub const TASK_KEYS: TableKeys = TableKeys { number: 1 };
pub const RESOURCE_KEYS: TableKeys = TableKeys { number: 2 };
pub const CALENDAR_KEYS: TableKeys = TableKeys { number: 3 };
pub const BOOKING_KEYS: TableKeys = TableKeys { number: 4 };
pub const DEPENDENCY_KEYS: TableKeys = TableKeys { number: 5 };

/// Keys of the project properties.
pub mod prop {
    pub const COMPANY: u32 = 0x0240_0000;
    pub const START: u32 = 0x0240_0002;
    pub const FINISH: u32 = 0x0240_0003;
    pub const TITLE: u32 = 0x0240_0008;
    pub const AUTHOR: u32 = 0x0240_000C;
    pub const CALENDAR_NAME: u32 = 0x0240_000E;
    /// Default start of the working day, in tenths of a minute.
    pub const DAY_START: u32 = 0x0240_001C;
    pub const MINUTES_PER_DAY: u32 = 0x0240_001D;
    pub const MINUTES_PER_WEEK: u32 = 0x0240_001E;
    /// Default end of the working day, in tenths of a minute.
    pub const DAY_FINISH: u32 = 0x0240_0021;
    /// The comma separated list of table storages.
    pub const TABLES: u32 = 0x0240_03E8;
    /// Root properties: the application version, as "16,0,build,build".
    pub const APP_VERSION: u32 = 0x3540_0010;
    pub const APP_VERSION_SAVED: u32 = 0x3540_000C;
    /// Root properties: the password flag, whose zero means unprotected.
    pub const PASSWORD_FLAG: u32 = 0x3540_0000;
    pub const PASSWORD_FLAG_2: u32 = 0x3540_0001;
}

/// Task table.
pub mod task {
    /// A full record in `FixedData` and in `Fixed2Data`.
    pub const FIXED_WIDTH: usize = 202;
    pub const FIXED2_WIDTH: usize = 64;
    /// Items in `FixedMeta` and `Fixed2Meta`.
    pub const META_WIDTH: usize = 47;
    pub const META2_WIDTH: usize = 96;
    /// Rows of bookkeeping before the first task.
    pub const RESERVED_ROWS: u32 = 3;

    /// Field indices, and where Project 2016 puts them in the record.
    pub const ID: (u16, usize) = (23, 0);
    pub const UID: (u16, usize) = (86, 4);
    /// Work and cost are floats: work in thousandths of a minute, money in
    /// hundredths of the currency unit.
    pub const WORK: (u16, usize) = (0, 8);
    pub const ACTUAL_WORK: (u16, usize) = (2, 16);
    pub const REMAINING_WORK: (u16, usize) = (4, 24);
    pub const COST: (u16, usize) = (5, 32);
    pub const ACTUAL_COST: (u16, usize) = (7, 40);
    pub const FIXED_COST: (u16, usize) = (8, 48);
    pub const REMAINING_COST: (u16, usize) = (10, 56);
    pub const CONSTRAINT_TYPE: (u16, usize) = (17, 64);
    pub const CONSTRAINT_DATE: (u16, usize) = (18, 66);
    pub const PRIORITY: (u16, usize) = (25, 78);
    pub const DURATION: (u16, usize) = (29, 84);
    pub const REMAINING_DURATION: (u16, usize) = (31, 88);
    pub const PERCENT_COMPLETE: (u16, usize) = (32, 92);
    pub const START: (u16, usize) = (35, 96);
    pub const FINISH: (u16, usize) = (36, 100);
    pub const EARLY_START: (u16, usize) = (37, 104);
    pub const EARLY_FINISH: (u16, usize) = (38, 108);
    pub const LATE_START: (u16, usize) = (39, 112);
    pub const LATE_FINISH: (u16, usize) = (40, 116);
    pub const ACTUAL_START: (u16, usize) = (41, 120);
    pub const ACTUAL_FINISH: (u16, usize) = (42, 124);
    pub const CREATED: (u16, usize) = (93, 128);
    /// A value every row of a Project 2016 file carries, as 8. What it means
    /// has not been established.
    pub const UNKNOWN_178: (u16, usize) = (178, 162);
    /// Fixed Cost Accrual, by the codes of `Accrual`. The 3 every row of a
    /// Project 2016 file carries is Prorated, Project's default.
    pub const FIXED_COST_ACCRUAL: (u16, usize) = (200, 166);
    /// The unit a duration is shown in: 7 is days.
    pub const DURATION_UNITS: (u16, usize) = (181, 164);
    pub const OUTLINE_LEVEL: (u16, usize) = (249, 172);
    pub const DEADLINE: (u16, usize) = (437, 182);
    /// In `Fixed2Data`.
    pub const GUID: (u16, usize) = (1143, 0);

    /// Variable data keys.
    pub const NAME: u16 = 14;
    pub const NOTES: u16 = 15;
    pub const CONTACT: u16 = 112;
    /// The hyperlink's text, address and sub-address in one value.
    pub const HYPERLINK: u16 = 215;
    /// The unit custom durations are shown in, kept beside each one.
    pub const DURATION_UNITS_OF: [(u16, u16); 10] = [
        (103, 183),
        (104, 184),
        (105, 185),
        (275, 337),
        (276, 338),
        (277, 339),
        (278, 340),
        (279, 341),
        (280, 342),
        (281, 343),
    ];

    /// Flags in a task's `FixedMeta` item, as (byte, bit). Both agree with
    /// every row of the reference file.
    pub const MILESTONE_FLAG: (usize, u8) = (10, 1);
    pub const SUMMARY_FLAG: (usize, u8) = (12, 3);
    /// Further flags in the same item, as MPXJ documents them for Project
    /// 2013 and later.
    pub const MARKED_FLAG: (usize, u8) = (12, 1);
    pub const ROLLUP_FLAG: (usize, u8) = (12, 2);
    pub const HIDE_BAR_FLAG: (usize, u8) = (12, 7);
    /// Manual scheduling, in the `Fixed2Meta` item. The reference file's
    /// tasks are all scheduled the same way, so it could not be told apart
    /// there; MPXJ documents the same bit as the task mode for Project 2016.
    pub const MANUAL_FLAG: (usize, u8) = (8, 7);
    /// Set on every task that is active, in the `Fixed2Meta` item.
    pub const ACTIVE_FLAG: (usize, u8) = (8, 6);

    /// Where custom flag `number` (1 to 20) sits in the `FixedMeta` item.
    /// Flags 1 to 10 run from bit 1 of byte 24, flags 11 to 20 from bit 1 of
    /// byte 33.
    pub fn custom_flag(number: u8) -> Option<(usize, u8)> {
        let (start, n) = match number {
            1..=10 => (24, number - 1),
            11..=20 => (33, number - 11),
            _ => return None,
        };
        let bit = n as usize + 1;
        Some((start + bit / 8, (bit % 8) as u8))
    }

    pub const DEFAULT_PRIORITY: u16 = 500;
    pub const DAYS_UNIT: u16 = 7;

    /// The fields of one baseline, all kept in the variable data.
    #[derive(Debug, Clone, Copy)]
    pub struct BaselineFields {
        pub start: u16,
        pub finish: u16,
        /// In tenths of a minute, like a task's duration.
        pub duration: u16,
        pub duration_units: u16,
        pub work: u16,
        pub cost: u16,
    }

    /// Baseline, then Baseline 1 to 10. From Baseline 1 each set takes eleven
    /// field numbers, with a gap of seven between Baseline 5 and 6.
    pub fn baseline(slot: usize) -> Option<BaselineFields> {
        if slot == 0 {
            return Some(BaselineFields {
                start: 43,
                finish: 44,
                duration: 27,
                duration_units: 179,
                work: 1,
                cost: 6,
            });
        }
        const FIRST: [u16; 10] = [482, 493, 504, 515, 526, 544, 555, 566, 577, 588];
        let base = *FIRST.get(slot - 1)?;
        Some(BaselineFields {
            start: base,
            finish: base + 1,
            cost: base + 2,
            work: base + 3,
            duration: base + 5,
            duration_units: base + 6,
        })
    }
}

/// Field numbers of the spare fields, Text1 to Text30 and the rest.
///
/// The first few of each sort were in the original tables, interleaved, and
/// the rest were added later as one block, which is why each sort's numbers
/// jump partway. These are the same numbers Project's own `PjField` values
/// carry in their lower half.
pub mod custom {
    use crate::model::{CustomField, CustomKind};

    pub fn task(field: CustomField) -> Option<u16> {
        let n = field.number as u16;
        if n == 0 || n > field.kind.count() as u16 {
            return None;
        }
        Some(match field.kind {
            CustomKind::Text if n <= 5 => 51 + 3 * (n - 1),
            CustomKind::Text if n <= 10 => 66 + (n - 6),
            CustomKind::Text => 317 + (n - 11),
            CustomKind::Start if n <= 5 => 52 + 3 * (n - 1),
            CustomKind::Start => 282 + 2 * (n - 6),
            CustomKind::Finish if n <= 5 => 53 + 3 * (n - 1),
            CustomKind::Finish => 283 + 2 * (n - 6),
            CustomKind::Number if n <= 5 => 87 + (n - 1),
            CustomKind::Number => 302 + (n - 6),
            CustomKind::Flag if n <= 10 => 72 + (n - 1),
            CustomKind::Flag => 292 + (n - 11),
            CustomKind::Date => 265 + (n - 1),
            CustomKind::Duration if n <= 3 => 103 + (n - 1),
            CustomKind::Duration => 275 + (n - 4),
            CustomKind::Cost if n <= 3 => 106 + (n - 1),
            CustomKind::Cost => 258 + (n - 4),
        })
    }

    /// Resource fields. Flags are left out: a resource keeps them as bits in
    /// its metadata, which this crate does not carry for resources.
    pub fn resource(field: CustomField) -> Option<u16> {
        let n = field.number as u16;
        if n == 0 || n > field.kind.count() as u16 {
            return None;
        }
        Some(match field.kind {
            CustomKind::Text if n <= 2 => 8 + (n - 1),
            CustomKind::Text if n <= 5 => 30 + (n - 3),
            CustomKind::Text if n <= 10 => 97 + (n - 6),
            CustomKind::Text => 225 + (n - 11),
            CustomKind::Start if n <= 5 => 102 + (n - 1),
            CustomKind::Start => 220 + (n - 6),
            CustomKind::Finish if n <= 5 => 107 + (n - 1),
            CustomKind::Finish => 190 + (n - 6),
            CustomKind::Number if n <= 5 => 112 + (n - 1),
            CustomKind::Number => 205 + (n - 6),
            CustomKind::Date => 173 + (n - 1),
            CustomKind::Duration if n <= 3 => 117 + (n - 1),
            CustomKind::Duration => 183 + (n - 4),
            CustomKind::Cost if n <= 3 => 123 + (n - 1),
            CustomKind::Cost => 166 + (n - 4),
            CustomKind::Flag => return None,
        })
    }

    /// Every field of every sort, in a fixed order.
    pub fn all() -> impl Iterator<Item = CustomField> {
        CustomKind::ALL
            .into_iter()
            .flat_map(|kind| (1..=kind.count()).map(move |number| CustomField { kind, number }))
    }
}

/// Resource table.
pub mod resource {
    pub const FIXED_WIDTH: usize = 172;
    pub const FIXED2_WIDTH: usize = 40;
    pub const META_WIDTH: usize = 37;
    pub const META2_WIDTH: usize = 51;
    pub const RESERVED_ROWS: u32 = 3;

    pub const ID: (u16, usize) = (0, 0);
    pub const UID: (u16, usize) = (27, 4);
    /// Maximum units, as a float where 10000 is one full-time unit.
    pub const MAX_UNITS: (u16, usize) = (4, 8);
    /// Rates are floats in money per hour.
    pub const STANDARD_RATE: (u16, usize) = (6, 16);
    pub const OVERTIME_RATE: (u16, usize) = (7, 24);
    /// Money, as floats in hundredths.
    pub const ACTUAL_COST: (u16, usize) = (11, 32);
    pub const COST: (u16, usize) = (12, 40);
    pub const COST_PER_USE: (u16, usize) = (18, 72);
    /// By the codes of `Accrual`.
    pub const ACCRUE_AT: (u16, usize) = (19, 80);
    pub const GUID: (u16, usize) = (728, 0);

    pub const NAME: u16 = 1;
    pub const INITIALS: u16 = 2;
    /// Not confirmed against a file that has a group.
    pub const GROUP: u16 = 3;
    pub const MATERIAL_LABEL: u16 = 299;
    pub const HYPERLINK: u16 = 136;

    /// Generic, in the `Fixed2Meta` item of the 51 byte layout Project 2013
    /// and later write, as MPXJ documents it.
    pub const GENERIC_FLAG: (usize, u8) = (35, 7);
}

/// Assignment table.
pub mod booking {
    pub const FIXED_WIDTH: usize = 110;
    pub const FIXED2_WIDTH: usize = 48;
    pub const META_WIDTH: usize = 34;
    pub const META2_WIDTH: usize = 53;

    pub const UID: (u16, usize) = (0, 0);
    pub const TASK_UID: (u16, usize) = (1, 4);
    pub const RESOURCE_UID: (u16, usize) = (2, 8);
    /// Units, as a float where 10000 is one full-time unit.
    pub const UNITS: (u16, usize) = (7, 12);
    /// Work, as a float in thousandths of a minute.
    pub const WORK: (u16, usize) = (8, 20);
    pub const ACTUAL_WORK: (u16, usize) = (10, 28);
    pub const REMAINING_WORK: (u16, usize) = (12, 44);
    pub const START: (u16, usize) = (20, 52);
    pub const FINISH: (u16, usize) = (21, 56);
    /// Money, as floats in hundredths.
    pub const COST: (u16, usize) = (26, 68);
    pub const ACTUAL_COST: (u16, usize) = (28, 76);
    /// The rate table, A to E as 0 to 4.
    pub const RATE_TABLE: (u16, usize) = (80, 94);
    pub const GUID: (u16, usize) = (636, 0);

    pub const NOTES: u16 = 71;
}

/// Dependency table.
pub mod dependency {
    pub const FIXED_WIDTH: usize = 20;
    pub const FIXED2_WIDTH: usize = 48;
    pub const META_WIDTH: usize = 10;
    pub const META2_WIDTH: usize = 9;

    pub const UID: (u16, usize) = (0, 0);
    pub const PREDECESSOR: (u16, usize) = (2, 4);
    pub const SUCCESSOR: (u16, usize) = (5, 8);
    pub const KIND: (u16, usize) = (7, 12);
    /// Where Project 2013 and later keep the lag. Project 2010 kept it at 16.
    pub const LAG: (u16, usize) = (9, 14);
    pub const LAG_UNITS: (u16, usize) = (10, 18);
}

/// Calendar table.
pub mod calendar {
    pub const FIXED_WIDTH: usize = 12;
    pub const FIXED2_WIDTH: usize = 48;
    pub const META_WIDTH: usize = 10;
    pub const META2_WIDTH: usize = 10;
    pub const RESERVED_ROWS: u32 = 4;

    pub const BASE_UID: (u16, usize) = (6, 0);
    pub const RESOURCE_UID: (u16, usize) = (7, 4);
    pub const UID: (u16, usize) = (9, 8);

    pub const NAME: u16 = 1;
    pub const DATA: u16 = 8;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{CustomField, CustomKind};

    #[test]
    fn custom_flags_sit_where_project_keeps_them() {
        // Project reads each run of flags as a little-endian word from bit 1.
        assert_eq!(task::custom_flag(1), Some((24, 1)));
        assert_eq!(task::custom_flag(7), Some((24, 7)));
        assert_eq!(task::custom_flag(8), Some((25, 0)));
        assert_eq!(task::custom_flag(10), Some((25, 2)));
        assert_eq!(task::custom_flag(11), Some((33, 1)));
        assert_eq!(task::custom_flag(20), Some((34, 2)));
        assert_eq!(task::custom_flag(0), None);
        assert_eq!(task::custom_flag(21), None);
    }

    #[test]
    fn baselines_and_spare_fields_have_distinct_numbers() {
        let mut seen = std::collections::HashSet::new();
        for slot in 0..crate::model::BASELINE_COUNT {
            let b = task::baseline(slot).expect("every slot has fields");
            for index in [b.start, b.finish, b.duration, b.duration_units, b.work, b.cost] {
                assert!(seen.insert(index), "baseline {slot} reuses {index}");
            }
        }
        assert!(task::baseline(crate::model::BASELINE_COUNT).is_none());
        for field in custom::all() {
            let index = custom::task(field).expect("every task field has a number");
            assert!(seen.insert(index), "{field:?} reuses {index}");
        }
        assert_eq!(custom::task(CustomField { kind: CustomKind::Text, number: 1 }), Some(51));
        assert_eq!(custom::task(CustomField { kind: CustomKind::Text, number: 31 }), None);
        assert_eq!(custom::resource(CustomField { kind: CustomKind::Flag, number: 1 }), None);
        let resource: std::collections::HashSet<u16> = custom::all().filter_map(custom::resource).collect();
        assert_eq!(resource.len(), custom::all().filter(|f| f.kind != CustomKind::Flag).count());
    }
}

/// Field map entry categories, which say what kind of value a field holds.
pub mod category {
    pub const SHORT: u16 = 0x02;
    pub const INT: u16 = 0x03;
    /// A float holding a plain number or a rate.
    pub const NUMBER: u16 = 0x05;
    pub const TEXT: u16 = 0x08;
    pub const DATE: u16 = 0x13;
    pub const BLOB: u16 = 0x1D;
    pub const GUID: u16 = 0x48;
    /// A float holding work or money.
    pub const AMOUNT: u16 = 0x65;
    pub const UNITS: u16 = 0x66;
}
