//! Writing plans and reading them back.
//!
//! Every plan here is built in code, written with the crate's writer and read
//! with its reader, and every field the model carries is compared. That proves
//! the writer and the reader agree with each other. It cannot prove Microsoft
//! Project agrees with either, which only opening the files in Project can.

use std::io::Read;

use alterion_mpp_parser::{
    Accrual, Baseline, Booking, Calendar, CalendarDay, CalendarException, Constraint,
    CustomField, CustomKind, CustomValue, LinkKind, Plan, Predecessor, Properties, Resource,
    Shift, Task, WorkWeek, BASELINE_COUNT,
};
use chrono::{NaiveDate, NaiveDateTime};

fn at(y: i32, m: u32, d: u32, h: u32, min: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(y, m, d)
        .unwrap()
        .and_hms_opt(h, min, 0)
        .unwrap()
}

fn office_day() -> CalendarDay {
    CalendarDay::Working(vec![
        Shift { start_minutes: 8 * 60, end_minutes: 12 * 60 },
        Shift { start_minutes: 13 * 60, end_minutes: 17 * 60 },
    ])
}

fn plan() -> Plan {
    let week = [
        CalendarDay::NonWorking,
        office_day(),
        office_day(),
        office_day(),
        office_day(),
        CalendarDay::Working(vec![Shift { start_minutes: 8 * 60, end_minutes: 12 * 60 }]),
        CalendarDay::NonWorking,
    ];
    Plan {
        properties: Properties {
            title: Some("Harbour wall refit".into()),
            author: Some("Planner".into()),
            company: Some("Example Works".into()),
            start: Some(at(2026, 3, 2, 8, 0)),
            finish: Some(at(2026, 4, 17, 17, 0)),
            minutes_per_day: Some(480),
            minutes_per_week: Some(2160),
            calendar_name: Some("Site week".into()),
        },
        calendars: vec![
            Calendar {
                uid: 1,
                name: Some("Site week".into()),
                days: week.clone(),
                exceptions: vec![
                    CalendarException {
                        name: Some("Spring holiday".into()),
                        from: NaiveDate::from_ymd_opt(2026, 4, 3).unwrap(),
                        to: NaiveDate::from_ymd_opt(2026, 4, 6).unwrap(),
                        shifts: Vec::new(),
                    },
                    CalendarException {
                        name: None,
                        from: NaiveDate::from_ymd_opt(2026, 3, 14).unwrap(),
                        to: NaiveDate::from_ymd_opt(2026, 3, 14).unwrap(),
                        shifts: vec![Shift { start_minutes: 9 * 60, end_minutes: 13 * 60 }],
                    },
                ],
                work_weeks: vec![WorkWeek {
                    name: Some("Long days".into()),
                    from: NaiveDate::from_ymd_opt(2026, 3, 16).unwrap(),
                    to: NaiveDate::from_ymd_opt(2026, 3, 27).unwrap(),
                    days: [
                        CalendarDay::NonWorking,
                        CalendarDay::Working(vec![Shift { start_minutes: 7 * 60, end_minutes: 19 * 60 }]),
                        CalendarDay::Default,
                        CalendarDay::Default,
                        CalendarDay::Default,
                        CalendarDay::Default,
                        CalendarDay::NonWorking,
                    ],
                }],
                ..Default::default()
            },
            Calendar {
                uid: 2,
                name: Some("Night".into()),
                days: [
                    CalendarDay::NonWorking,
                    CalendarDay::Working(vec![Shift { start_minutes: 22 * 60, end_minutes: 24 * 60 }]),
                    CalendarDay::Working(vec![Shift { start_minutes: 0, end_minutes: 6 * 60 }]),
                    CalendarDay::Default,
                    CalendarDay::Default,
                    CalendarDay::Default,
                    CalendarDay::NonWorking,
                ],
                ..Default::default()
            },
            Calendar {
                uid: 3,
                name: Some("Diver".into()),
                base_uid: Some(1),
                resource_uid: Some(2),
                exceptions: vec![CalendarException {
                    name: Some("Leave".into()),
                    from: NaiveDate::from_ymd_opt(2026, 3, 23).unwrap(),
                    to: NaiveDate::from_ymd_opt(2026, 3, 27).unwrap(),
                    shifts: Vec::new(),
                }],
                ..Default::default()
            },
        ],
        tasks: vec![
            Task {
                uid: 1,
                id: Some(1),
                name: Some("Survey and design".into()),
                outline_level: Some(1),
                is_summary: true,
                start: Some(at(2026, 3, 2, 8, 0)),
                finish: Some(at(2026, 3, 13, 17, 0)),
                duration_minutes: Some(10 * 480),
                percent_complete: Some(40),
                ..Default::default()
            },
            Task {
                uid: 2,
                id: Some(2),
                name: Some("Dive survey".into()),
                notes: Some("Tide tables first.\nTwo divers, one standby {always}.\nCaf\u{e9} at 10:30".into()),
                outline_level: Some(2),
                start: Some(at(2026, 3, 2, 8, 0)),
                finish: Some(at(2026, 3, 6, 17, 0)),
                duration_minutes: Some(5 * 480),
                percent_complete: Some(100),
                constraint: Some(Constraint::StartNoEarlierThan),
                constraint_date: Some(at(2026, 3, 2, 8, 0)),
                ..Default::default()
            },
            Task {
                uid: 7,
                id: Some(3),
                name: Some("Design sign-off".into()),
                outline_level: Some(2),
                is_milestone: true,
                start: Some(at(2026, 3, 13, 17, 0)),
                finish: Some(at(2026, 3, 13, 17, 0)),
                duration_minutes: Some(0),
                percent_complete: Some(0),
                constraint: Some(Constraint::MustFinishOn),
                constraint_date: Some(at(2026, 3, 13, 17, 0)),
                deadline: Some(at(2026, 3, 16, 17, 0)),
                predecessors: vec![Predecessor { uid: 2, kind: LinkKind::FinishToStart, lag_minutes: 0 }],
                ..Default::default()
            },
            Task {
                uid: 4,
                id: Some(4),
                name: Some("Rebuild wall".into()),
                outline_level: Some(1),
                start: Some(at(2026, 3, 18, 13, 30)),
                finish: Some(at(2026, 4, 17, 17, 0)),
                duration_minutes: Some(22 * 480 - 210),
                percent_complete: Some(0),
                constraint: Some(Constraint::AsSoonAsPossible),
                deadline: Some(at(2026, 4, 30, 17, 0)),
                is_manual: true,
                predecessors: vec![
                    Predecessor { uid: 7, kind: LinkKind::FinishToStart, lag_minutes: 2 * 480 + 90 },
                    Predecessor { uid: 2, kind: LinkKind::StartToStart, lag_minutes: -480 },
                ],
                ..Default::default()
            },
            Task {
                uid: 5,
                id: Some(5),
                name: Some("Inspect".into()),
                outline_level: Some(1),
                start: Some(at(2026, 4, 16, 8, 0)),
                finish: Some(at(2026, 4, 17, 17, 0)),
                duration_minutes: Some(960),
                percent_complete: Some(0),
                constraint: Some(Constraint::FinishNoLaterThan),
                constraint_date: Some(at(2026, 4, 17, 17, 0)),
                predecessors: vec![
                    Predecessor { uid: 4, kind: LinkKind::FinishToFinish, lag_minutes: 0 },
                    Predecessor { uid: 1, kind: LinkKind::StartToFinish, lag_minutes: 30 },
                ],
                ..Default::default()
            },
        ],
        resources: vec![
            Resource {
                uid: 1,
                name: Some("Site lead".into()),
                initials: Some("SL".into()),
                group: Some("Crew".into()),
                max_units: Some(1.0),
                ..Default::default()
            },
            Resource {
                uid: 2,
                name: Some("Diver \u{c5}sa".into()),
                initials: Some("D\u{c5}".into()),
                group: None,
                max_units: Some(0.5),
                calendar_uid: Some(3),
                ..Default::default()
            },
        ],
        bookings: vec![
            Booking { task_uid: 2, resource_uid: 2, units: Some(0.5), ..Default::default() },
            Booking { task_uid: 2, resource_uid: 1, units: Some(1.0), ..Default::default() },
            Booking { task_uid: 4, resource_uid: 1, units: Some(0.25), ..Default::default() },
        ],
        ..Default::default()
    }
}

/// Compare everything the model carries, field by field, so a failure names
/// the field.
fn assert_same_tasks(wrote: &Plan, read: &Plan) {
    let read_rows = read.ordered_tasks();
    assert_eq!(read_rows.len(), wrote.tasks.len(), "task count");
    for (want, got) in wrote.tasks.iter().zip(read_rows) {
        let label = want.name.as_deref().unwrap_or("?");
        assert_eq!(got.uid, want.uid, "{label}: uid");
        assert_eq!(got.id, want.id, "{label}: id");
        assert_eq!(got.name, want.name, "{label}: name");
        assert_eq!(got.notes, want.notes, "{label}: notes");
        assert_eq!(got.outline_level, want.outline_level, "{label}: outline");
        assert_eq!(got.is_summary, want.is_summary, "{label}: summary");
        assert_eq!(got.is_milestone, want.is_milestone, "{label}: milestone");
        assert_eq!(got.is_manual, want.is_manual, "{label}: manual");
        assert_eq!(got.start, want.start, "{label}: start");
        assert_eq!(got.finish, want.finish, "{label}: finish");
        assert_eq!(got.duration_minutes, want.duration_minutes, "{label}: duration");
        assert_eq!(got.percent_complete, want.percent_complete, "{label}: percent complete");
        assert_eq!(got.constraint, want.constraint.or(Some(Constraint::AsSoonAsPossible)), "{label}: constraint");
        assert_eq!(got.constraint_date, want.constraint_date, "{label}: constraint date");
        assert_eq!(got.deadline, want.deadline, "{label}: deadline");
        assert_eq!(got.predecessors.len(), want.predecessors.len(), "{label}: link count");
        for (w, g) in want.predecessors.iter().zip(&got.predecessors) {
            assert_eq!(g.uid, w.uid, "{label}: predecessor");
            assert_eq!(g.kind, w.kind, "{label}: link kind");
            assert_eq!(g.lag_minutes, w.lag_minutes, "{label}: lag");
        }
    }
}

#[test]
fn every_field_survives_writing_and_reading() {
    let wrote = plan();
    let bytes = alterion_mpp_parser::to_bytes(&wrote).expect("the plan writes");
    let read = alterion_mpp_parser::read_bytes(&bytes).expect("the written file reads");

    assert!(read.warnings.is_empty(), "no warnings: {:?}", read.warnings);
    assert_eq!(read.written_by, "Microsoft.Project 16.0");

    let p = &read.properties;
    let w = &wrote.properties;
    assert_eq!(p.title, w.title);
    assert_eq!(p.author, w.author);
    assert_eq!(p.company, w.company);
    assert_eq!(p.start, w.start);
    assert_eq!(p.finish, w.finish);
    assert_eq!(p.minutes_per_day, w.minutes_per_day);
    assert_eq!(p.minutes_per_week, w.minutes_per_week);
    assert_eq!(p.calendar_name, w.calendar_name);

    assert_same_tasks(&wrote, &read);

    // Project's own summary row for the plan is written, named after it.
    let summary = read.tasks.iter().find(|t| t.uid == 0).expect("the project summary row");
    assert_eq!(summary.name, w.title);
    assert_eq!(summary.outline_level, Some(0));
    assert!(summary.is_summary);

    // Resources come back named, with Project's unnamed resource zero left out.
    assert_eq!(read.resources.len(), wrote.resources.len());
    for (want, got) in wrote.resources.iter().zip(&read.resources) {
        assert_eq!(got.uid, want.uid);
        assert_eq!(got.name, want.name);
        assert_eq!(got.initials, want.initials);
        assert_eq!(got.group, want.group);
        assert_eq!(got.max_units, want.max_units);
        assert_eq!(got.calendar_uid, want.calendar_uid);
    }

    assert_eq!(read.bookings.len(), wrote.bookings.len());
    for (want, got) in wrote.bookings.iter().zip(&read.bookings) {
        assert_eq!(got.task_uid, want.task_uid);
        assert_eq!(got.resource_uid, want.resource_uid);
        assert_eq!(got.units, want.units);
    }

    assert_eq!(read.calendars, wrote.calendars);
}

/// A plan carrying money, baselines, spare fields and the yes or no fields,
/// every one set to something other than its default.
fn costed_plan() -> Plan {
    let field = |kind, number| CustomField { kind, number };
    let mut baselines: [Option<Baseline>; BASELINE_COUNT] = Default::default();
    baselines[0] = Some(Baseline {
        start: Some(at(2026, 3, 2, 8, 0)),
        finish: Some(at(2026, 3, 6, 17, 0)),
        duration_minutes: Some(5 * 480),
        work_minutes: Some(40 * 60),
        cost: Some(2_400.0),
    });
    baselines[6] = Some(Baseline {
        start: Some(at(2026, 3, 9, 8, 0)),
        finish: Some(at(2026, 3, 13, 17, 0)),
        duration_minutes: Some(5 * 480),
        work_minutes: None,
        cost: Some(2_650.5),
    });
    baselines[10] = Some(Baseline { cost: Some(1.25), ..Default::default() });

    Plan {
        tasks: vec![
            Task {
                uid: 1,
                id: Some(1),
                name: Some("Dive survey".into()),
                outline_level: Some(1),
                start: Some(at(2026, 3, 2, 8, 0)),
                finish: Some(at(2026, 3, 6, 17, 0)),
                duration_minutes: Some(5 * 480),
                work_minutes: Some(60 * 60),
                actual_work_minutes: Some(12 * 60),
                cost: Some(3_150.75),
                actual_cost: Some(640.0),
                fixed_cost: Some(250.0),
                fixed_cost_accrual: Some(Accrual::End),
                actual_start: Some(at(2026, 3, 2, 8, 0)),
                created: Some(at(2026, 2, 20, 9, 15)),
                contact: Some("Harbour master".into()),
                is_marked: true,
                is_rollup: true,
                hide_bar: true,
                baselines,
                custom: vec![
                    (field(CustomKind::Text, 1), CustomValue::Text("Civil".into())),
                    (field(CustomKind::Text, 30), CustomValue::Text("Last slot".into())),
                    (field(CustomKind::Number, 7), CustomValue::Number(42.5)),
                    (field(CustomKind::Cost, 2), CustomValue::Cost(1_250.75)),
                    (field(CustomKind::Cost, 10), CustomValue::Cost(-3.5)),
                    (field(CustomKind::Duration, 4), CustomValue::Duration(3 * 480)),
                    (field(CustomKind::Date, 1), CustomValue::Date(at(2026, 10, 1, 0, 0))),
                    (field(CustomKind::Start, 6), CustomValue::Date(at(2026, 3, 3, 8, 0))),
                    (field(CustomKind::Finish, 5), CustomValue::Date(at(2026, 3, 4, 17, 0))),
                    (field(CustomKind::Flag, 1), CustomValue::Flag(true)),
                    (field(CustomKind::Flag, 9), CustomValue::Flag(true)),
                    (field(CustomKind::Flag, 20), CustomValue::Flag(true)),
                ],
                ..Default::default()
            },
            Task {
                uid: 2,
                id: Some(2),
                name: Some("Parked".into()),
                outline_level: Some(1),
                duration_minutes: Some(480),
                is_inactive: true,
                ..Default::default()
            },
        ],
        resources: vec![Resource {
            uid: 1,
            name: Some("Diver".into()),
            max_units: Some(1.0),
            standard_rate: Some(65.5),
            overtime_rate: Some(90.0),
            cost_per_use: Some(120.0),
            accrue_at: Some(Accrual::Start),
            cost: Some(3_000.0),
            actual_cost: Some(500.25),
            material_label: Some("dives".into()),
            is_generic: true,
            custom: vec![
                (field(CustomKind::Text, 3), CustomValue::Text("Commercial".into())),
                (field(CustomKind::Number, 20), CustomValue::Number(7.0)),
                (field(CustomKind::Cost, 4), CustomValue::Cost(19.99)),
                (field(CustomKind::Finish, 10), CustomValue::Date(at(2026, 5, 1, 17, 0))),
            ],
            ..Default::default()
        }],
        bookings: vec![Booking {
            task_uid: 1,
            resource_uid: 1,
            units: Some(1.0),
            work_minutes: Some(36 * 60),
            actual_work_minutes: Some(8 * 60),
            cost: Some(2_478.0),
            actual_cost: Some(524.0),
            rate_table: Some(2),
            notes: Some("Bring the spare regulator.".into()),
        }],
        ..Default::default()
    }
}

#[test]
fn costs_baselines_and_spare_fields_survive_writing_and_reading() {
    let wrote = costed_plan();
    let read = alterion_mpp_parser::read_bytes(&alterion_mpp_parser::to_bytes(&wrote).unwrap()).unwrap();
    assert!(read.warnings.is_empty(), "no warnings: {:?}", read.warnings);

    let rows = read.ordered_tasks();
    let (want, got) = (&wrote.tasks[0], rows[0]);
    assert_eq!(got.work_minutes, want.work_minutes);
    assert_eq!(got.actual_work_minutes, want.actual_work_minutes);
    assert_eq!(got.cost, want.cost);
    assert_eq!(got.actual_cost, want.actual_cost);
    assert_eq!(got.fixed_cost, want.fixed_cost);
    assert_eq!(got.fixed_cost_accrual, want.fixed_cost_accrual);
    assert_eq!(got.actual_start, want.actual_start);
    assert_eq!(got.actual_finish, None);
    assert_eq!(got.created, want.created);
    assert_eq!(got.contact, want.contact);
    assert!(got.is_marked && got.is_rollup && got.hide_bar);
    assert!(!got.is_inactive);
    assert_eq!(got.baselines, want.baselines);

    let mut want_custom = want.custom.clone();
    let mut got_custom = got.custom.clone();
    want_custom.sort_by_key(|(field, _)| *field);
    got_custom.sort_by_key(|(field, _)| *field);
    assert_eq!(got_custom, want_custom);

    // The second task has none of it, and is inactive.
    let plain = rows[1];
    assert!(plain.is_inactive);
    assert!(!plain.is_marked && !plain.is_rollup && !plain.hide_bar);
    assert!(plain.custom.is_empty());
    assert!(plain.baselines.iter().all(Option::is_none));
    assert_eq!(plain.cost, Some(0.0));
    assert_eq!(plain.fixed_cost_accrual, Some(Accrual::Prorated), "Project's default");

    let (want, got) = (&wrote.resources[0], &read.resources[0]);
    assert_eq!(got.standard_rate, want.standard_rate);
    assert_eq!(got.overtime_rate, want.overtime_rate);
    assert_eq!(got.cost_per_use, want.cost_per_use);
    assert_eq!(got.accrue_at, want.accrue_at);
    assert_eq!(got.cost, want.cost);
    assert_eq!(got.actual_cost, want.actual_cost);
    assert_eq!(got.material_label, want.material_label);
    assert!(got.is_generic);
    assert_eq!(got.custom, want.custom);

    let (want, got) = (&wrote.bookings[0], &read.bookings[0]);
    assert_eq!(got.work_minutes, want.work_minutes);
    assert_eq!(got.actual_work_minutes, want.actual_work_minutes);
    assert_eq!(got.cost, want.cost);
    assert_eq!(got.actual_cost, want.actual_cost);
    assert_eq!(got.rate_table, want.rate_table);
    assert_eq!(got.notes, want.notes);
}

#[test]
fn a_file_with_no_active_bits_reads_as_all_active() {
    // Earlier releases of this crate never set the active bit. Their files
    // must not open as a plan of nothing but inactive tasks.
    let mut wrote = costed_plan();
    // Project's own summary row too, or the writer makes an active one.
    wrote.tasks.push(Task { uid: 0, id: Some(0), outline_level: Some(0), ..Default::default() });
    for task in &mut wrote.tasks {
        task.is_inactive = true;
    }
    let read = alterion_mpp_parser::read_bytes(&alterion_mpp_parser::to_bytes(&wrote).unwrap()).unwrap();
    assert!(read.ordered_tasks().iter().all(|t| !t.is_inactive));
}

#[test]
fn an_empty_plan_writes_a_file_with_a_default_calendar() {
    let read = alterion_mpp_parser::read_bytes(
        &alterion_mpp_parser::to_bytes(&Plan::default()).expect("writes"),
    )
    .expect("reads");
    assert!(read.ordered_tasks().is_empty());
    assert!(read.resources.is_empty());
    assert_eq!(read.calendars.len(), 1);
    assert_eq!(read.calendars[0].name.as_deref(), Some("Standard"));
    assert_eq!(read.calendars[0].days, <[CalendarDay; 7]>::default());
    assert_eq!(read.properties.calendar_name.as_deref(), Some("Standard"));
}

#[test]
fn tasks_without_positions_keep_their_order() {
    let wrote = Plan {
        tasks: ["First", "Second", "Third"]
            .iter()
            .enumerate()
            .map(|(i, name)| Task {
                uid: 10 - i as u32,
                name: Some((*name).into()),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let read = alterion_mpp_parser::read_bytes(&alterion_mpp_parser::to_bytes(&wrote).unwrap()).unwrap();
    let names: Vec<_> = read.ordered_tasks().iter().map(|t| t.name.clone().unwrap()).collect();
    assert_eq!(names, ["First", "Second", "Third"]);
    let ids: Vec<_> = read.ordered_tasks().iter().map(|t| t.id).collect();
    assert_eq!(ids, [Some(1), Some(2), Some(3)]);
}

#[test]
fn a_plan_that_cannot_be_stored_is_refused_without_writing() {
    let mut wrote = plan();
    wrote.tasks[0].start = Some(at(1970, 1, 1, 8, 0));
    let path = std::env::temp_dir().join("alterion-mpp-refused.mpp");
    let _ = std::fs::remove_file(&path);
    assert!(alterion_mpp_parser::write(&wrote, &path).is_err());
    assert!(!path.exists(), "nothing is left behind");
}

#[test]
fn writing_to_a_path_reads_back() {
    let path = std::env::temp_dir().join("alterion-mpp-written.mpp");
    alterion_mpp_parser::write(&plan(), &path).expect("writes");
    let read = alterion_mpp_parser::read(&path).expect("reads");
    assert_same_tasks(&plan(), &read);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn the_same_plan_always_writes_the_same_streams() {
    // The container stamps its directory with the time it was written, so the
    // files differ in that; every stream inside them is identical.
    let first = alterion_mpp_parser::to_bytes(&plan()).unwrap();
    let second = alterion_mpp_parser::to_bytes(&plan()).unwrap();
    assert_eq!(layout(&first), layout(&second));
    for (path, is_stream) in layout(&first) {
        if is_stream {
            assert_eq!(stream(&first, &path), stream(&second, &path), "{path:?}");
        }
    }
}

// --------------------------------------------------------------- structure

/// Every storage and stream path in a compound file, with its kind.
fn layout(bytes: &[u8]) -> Vec<(String, bool)> {
    let file = cfb::CompoundFile::open(std::io::Cursor::new(bytes.to_vec())).unwrap();
    let mut entries: Vec<(String, bool)> = file
        .walk()
        .map(|e| (e.path().to_string_lossy().into_owned(), e.is_stream()))
        .collect();
    entries.sort();
    entries
}

fn stream(bytes: &[u8], path: &str) -> Vec<u8> {
    let mut file = cfb::CompoundFile::open(std::io::Cursor::new(bytes.to_vec())).unwrap();
    let mut out = Vec::new();
    file.open_stream(path).unwrap().read_to_end(&mut out).unwrap();
    out
}

/// The pattern a file written by Project 2016 follows, as observed in one,
/// stated here rather than copied from it.
///
/// The root holds `\x01CompObj`, both summary property sets, `Props14`,
/// the `/   114` storage and the minimal `/   214` presentation storage
/// required by MPXJ and ProjectLibre. The `/   114` storage holds `Props` and one storage per
/// table. The tables that carry records have all six of `FixedMeta`,
/// `FixedData`, `Fixed2Meta`, `Fixed2Data`, `VarMeta` and `Var2Data`; tasks,
/// resources and assignments have a `Props` of their own as well, and
/// calendars and dependencies do not. The empty tables have the four basic
/// streams, except that outline codes add the second fixed pair and label
/// associations have no `Var2Data`.
#[test]
fn the_container_follows_the_layout_project_writes() {
    let bytes = alterion_mpp_parser::to_bytes(&plan()).unwrap();
    let entries = layout(&bytes);
    let has = |path: &str, stream: bool| entries.iter().any(|(p, s)| p == path && *s == stream);

    // The compound file is version 3, with 512 byte sectors, as Project's is.
    assert_eq!(u16::from_le_bytes([bytes[26], bytes[27]]), 3);
    assert_eq!(&bytes[0..8], &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);

    for root_stream in [
        "/\u{1}CompObj",
        "/\u{5}SummaryInformation",
        "/\u{5}DocumentSummaryInformation",
        "/Props14",
        "/   114/Props",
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
        assert!(has(root_stream, true), "{root_stream:?}");
    }
    assert!(has("/   114", false));
    assert!(has("/   214", false));
    assert!(has("/   214/CVba", false));

    let six = ["FixedMeta", "FixedData", "Fixed2Meta", "Fixed2Data", "VarMeta", "Var2Data"];
    for (table, own_props) in [
        ("TBkndTask", true),
        ("TBkndRsc", true),
        ("TBkndAssn", true),
        ("TBkndCal", false),
        ("TBkndCons", false),
    ] {
        assert!(has(&format!("/   114/{table}"), false), "{table}");
        for name in six {
            assert!(has(&format!("/   114/{table}/{name}"), true), "{table}/{name}");
        }
        assert_eq!(has(&format!("/   114/{table}/Props"), true), own_props, "{table}/Props");
    }
    for (table, streams) in [
        ("TBkndOutlCode", &six[..]),
        ("TBkndLabel", &["FixedMeta", "FixedData", "VarMeta", "Var2Data"][..]),
        ("TBkndAttachment", &["FixedMeta", "FixedData", "VarMeta", "Var2Data"][..]),
        ("TBkndConversation", &["FixedMeta", "FixedData", "VarMeta", "Var2Data"][..]),
        ("TBkndChecklistItem", &["FixedMeta", "FixedData", "VarMeta", "Var2Data"][..]),
        ("TBkndLabelAssociation", &["FixedMeta", "FixedData", "VarMeta"][..]),
    ] {
        let under: Vec<&str> = entries
            .iter()
            .filter_map(|(p, _)| p.strip_prefix(&format!("/   114/{table}/")))
            .collect();
        let mut want = streams.to_vec();
        want.sort();
        let mut got = under.clone();
        got.sort();
        assert_eq!(got, want, "{table}");
    }

    // Every metadata stream opens with the magic word and counts what it
    // describes; every index stream counts its entries.
    for table in ["TBkndTask", "TBkndRsc", "TBkndAssn", "TBkndCal", "TBkndCons"] {
        let meta = stream(&bytes, &format!("/   114/{table}/FixedMeta"));
        let data = stream(&bytes, &format!("/   114/{table}/FixedData"));
        assert_eq!(&meta[0..4], &[0xBA, 0xAD, 0xDF, 0xFA], "{table}");
        assert_eq!(u32::from_le_bytes(meta[12..16].try_into().unwrap()) as usize, data.len(), "{table}");
        let index = stream(&bytes, &format!("/   114/{table}/VarMeta"));
        let count = u32::from_le_bytes(index[8..12].try_into().unwrap()) as usize;
        assert_eq!(index.len(), 24 + 12 * count, "{table}");
    }

    // The item widths of the metadata streams are the ones Project uses.
    for (table, width, width2) in [
        ("TBkndTask", 47, 96),
        ("TBkndRsc", 37, 51),
        ("TBkndAssn", 34, 53),
        ("TBkndCons", 10, 9),
        ("TBkndCal", 10, 10),
    ] {
        for (name, w) in [("FixedMeta", width), ("Fixed2Meta", width2)] {
            let meta = stream(&bytes, &format!("/   114/{table}/{name}"));
            let count = u32::from_le_bytes(meta[8..12].try_into().unwrap()) as usize;
            if let Some(item) = (meta.len() - 16).checked_div(count) {
                assert_eq!(item, w, "{table}/{name}");
                assert_eq!(item * count, meta.len() - 16, "{table}/{name}");
            }
        }
    }
}
