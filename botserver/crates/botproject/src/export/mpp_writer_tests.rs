use super::*;
use chrono::{NaiveDate, Utc};
use serde_json::json;
use std::collections::BTreeMap;

use crate::export::mpp::{
    capabilities_json, export_mpp_copy, is_native_mpp_payload, MPP_NATIVE_WRITE_VERIFIED,
};
use crate::export::mpp_roundtrip::{
    deliver_mpp_copy, read_native_mpp_independently, MppPlanSnapshot,
};

fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).expect("fixture date")
}

fn sample() -> (Project, Vec<ProjectTask>, Vec<Resource>, Vec<ResourceAssignment>) {
    let project_id = Uuid::from_u128(70);
    let project = Project {
        id: project_id,
        organization_id: Uuid::nil(),
        name: "Writer Evaluation".to_string(),
        description: None,
        start_date: date(2026, 10, 5),
        end_date: Some(date(2026, 10, 7)),
        status: ProjectStatus::Planning,
        owner_id: Uuid::nil(),
        created_at: Utc::now(),
        updated_at: Utc::now(),
        settings: ProjectSettings::default(),
        status_date: None,
        revision: 1,
        baselines: Vec::new(),
        reporting_publications: Vec::new(),
        revision_rollbacks: Vec::new(),
    };
    let design_id = Uuid::from_u128(71);
    let build_id = Uuid::from_u128(72);
    let gate_id = Uuid::from_u128(73);
    let resource_id = Uuid::from_u128(74);
    let task = |id: Uuid, name: &str, start: NaiveDate, end: NaiveDate, milestone: bool, source_uid: i64| {
        ProjectTask {
            id,
            project_id,
            parent_id: None,
            name: name.to_string(),
            description: None,
            task_type: if milestone { TaskType::Milestone } else { TaskType::Task },
            start_date: start,
            end_date: end,
            duration_days: if milestone { 0 } else { 1 },
            duration_working_minutes: Some(if milestone { 0 } else { 480 }),
            percent_complete: 0,
            status: TaskStatus::NotStarted,
            priority: TaskPriority::Normal,
            assigned_to: Vec::new(),
            dependencies: Vec::new(),
            estimated_hours: None,
            actual_hours: None,
            cost: None,
            notes: None,
            wbs: "1".to_string(),
            outline_level: 1,
            is_milestone: milestone,
            is_summary: false,
            is_critical: false,
            created_at: Utc::now(),
            updated_at: Utc::now(),
            actual_start: None,
            actual_finish: None,
            remaining_duration_days: None,
            remaining_work_hours: None,
            physical_percent_complete: None,
            percent_work_complete: None,
            actual_work: Vec::new(),
            fixed_cost: None,
            is_manual: Some(false),
            meta: TaskMeta {
                source: SourceIdentity {
                    source_uid: Some(source_uid),
                    ..SourceIdentity::default()
                },
                ..TaskMeta::default()
            },
        }
    };
    let mut design = task(design_id, "Design", date(2026, 10, 5), date(2026, 10, 5), false, 1);
    let mut build = task(build_id, "Build", date(2026, 10, 6), date(2026, 10, 6), false, 2);
    build.dependencies.push(TaskDependency {
        predecessor_id: design_id,
        dependency_type: DependencyType::FinishToStart,
        lag_days: 0,
        lag_working_ticks: Some(0),
    });
    let mut gate = task(gate_id, "Release gate", date(2026, 10, 7), date(2026, 10, 7), true, 3);
    gate.dependencies.push(TaskDependency {
        predecessor_id: build_id,
        dependency_type: DependencyType::FinishToStart,
        lag_days: 0,
        lag_working_ticks: Some(0),
    });
    design.assigned_to.push(resource_id);
    build.assigned_to.push(resource_id);
    let resource = Resource {
        id: resource_id,
        project_id,
        user_id: None,
        name: "Engineer".to_string(),
        resource_type: ResourceType::Work,
        email: None,
        max_units: 100.0,
        standard_rate: Some(125.0),
        overtime_rate: None,
        cost_per_use: None,
        calendar_id: None,
        created_at: Utc::now(),
        meta: ResourceMeta {
            source: SourceIdentity {
                source_uid: Some(5),
                ..SourceIdentity::default()
            },
            ..ResourceMeta::default()
        },
    };
    let assignment = ResourceAssignment {
        id: Uuid::from_u128(75),
        task_id: build_id,
        resource_id,
        units: 50.0,
        work_hours: 4.0,
        start_date: date(2026, 10, 6),
        end_date: date(2026, 10, 6),
        cost: 500.0,
        meta: AssignmentMeta {
            source: SourceIdentity {
                source_uid: Some(1),
                ..SourceIdentity::default()
            },
            ..AssignmentMeta::default()
        },
    };
    (project, vec![design, build, gate], vec![resource], vec![assignment])
}

#[test]
fn licensed_local_writer_generates_native_mpp14_that_reopens_independently() {
    let (project, tasks, resources, assignments) = sample();
    let bytes = candidate_copy(&project, &tasks, &resources, &assignments)
        .expect("vendored 0.2.0 writer generates candidate bytes");

    assert!(is_native_mpp_payload(&bytes), "candidate is a real OLE/CFB container");
    let report = read_native_mpp_independently(&bytes)
        .expect("independent CFB reader accepts the generated Microsoft Project container");
    assert!(report.native_cfb);
    assert!(report.has_project_stream);
    assert!(report
        .stream_names
        .iter()
        .any(|name| name.eq_ignore_ascii_case("Props14")));

    let reopened = alterion_mpp_parser::read_bytes(&bytes)
        .expect("candidate reopens through the MPP14 reader");
    let by_uid = reopened
        .ordered_tasks()
        .into_iter()
        .map(|task| (task.uid, task))
        .collect::<BTreeMap<_, _>>();
    assert_eq!(by_uid.len(), 3);
    assert_eq!(by_uid[&1].name.as_deref(), Some("Design"));
    assert_eq!(by_uid[&2].name.as_deref(), Some("Build"));
    assert_eq!(by_uid[&2].predecessors.len(), 1);
    assert_eq!(by_uid[&2].predecessors[0].uid, 1);
    assert_eq!(by_uid[&2].predecessors[0].kind, LinkKind::FinishToStart);
    assert!(by_uid[&3].is_milestone);
    assert!(by_uid[&3].start.is_some());
    assert_eq!(by_uid[&3].start, by_uid[&3].finish);
    assert_eq!(by_uid[&3].duration_minutes, Some(0));
    assert_eq!(by_uid[&3].predecessors.len(), 1);
    assert_eq!(by_uid[&3].predecessors[0].uid, 2);
    assert_eq!(reopened.resources.len(), 1);
    assert_eq!(reopened.resources[0].uid, 5);
    assert_eq!(reopened.resources[0].name.as_deref(), Some("Engineer"));
    assert_eq!(reopened.bookings.len(), 1);
    assert_eq!(reopened.bookings[0].task_uid, 2);
    assert_eq!(reopened.bookings[0].resource_uid, 5);
    assert_eq!(reopened.bookings[0].units, Some(0.5));
    assert_eq!(reopened.bookings[0].work_minutes, Some(240));
}

#[test]
fn candidate_output_passes_save_copy_seam_but_native_write_stays_unadvertised() {
    let (project, tasks, resources, assignments) = sample();
    let bytes = candidate_copy(&project, &tasks, &resources, &assignments).expect("candidate");
    let artifact = deliver_mpp_copy(project.id, None, true, || Ok(bytes))
        .expect("save-copy seam accepts generated native MPP14");
    assert!(artifact.independent_reader.has_project_stream);

    assert!(
        !MPP_NATIVE_WRITE_VERIFIED,
        "desktop Microsoft Project round trip is still unrecorded"
    );
    let error = export_mpp_copy(project.id, &project, &tasks, &resources, &assignments)
        .expect_err("public native save stays refused until verified");
    assert_eq!(error.error, "unsupported_format");
    let caps = capabilities_json();
    assert_eq!(caps["export"]["mpp"]["write"], json!(false));
    assert_eq!(caps["export"]["mpp"]["verified_round_trips"], json!([]));
    let candidates = caps["writer"]["candidates"].as_array().expect("candidates");
    let local = candidates
        .iter()
        .find(|entry| entry["id"] == "licensed_local_writer")
        .expect("licensed local writer entry");
    assert_eq!(local["advertised"], json!(false));
    assert_eq!(local["status"], json!("evaluated_unverified_desktop_round_trip"));

    // Keep the snapshot type referenced: the desktop evidence record still
    // owns the expected/actual plan comparison outside this candidate check.
    let _ = std::mem::size_of::<MppPlanSnapshot>();
}

#[test]
fn candidate_maps_calendars_constraints_actuals_and_preserved_custom_fields() {
    use alterion_mpp_parser::{CalendarDay, Constraint, CustomField, CustomKind, CustomValue};

    let (mut project, mut tasks, mut resources, assignments) = sample();
    project.settings.working_windows = vec![WorkingWindow {
        weekday: Weekday::Monday,
        start_minute: 7 * 60 + 30,
        end_minute: 11 * 60 + 30,
    }];
    project.settings.calendar_exceptions = vec![CalendarException {
        date: date(2026, 10, 6),
        working: false,
        windows: Vec::new(),
        name: Some("Shutdown".to_string()),
    }];
    project.settings.calendars = vec![CalendarDefinition {
        uid: Some(2),
        name: Some("Site".to_string()),
        working_days: vec![Weekday::Monday, Weekday::Tuesday],
        working_windows: vec![WorkingWindow {
            weekday: Weekday::Monday,
            start_minute: 9 * 60,
            end_minute: 10 * 60,
        }],
        exceptions: Vec::new(),
        source: SourceIdentity::default(),
    }];
    resources[0].meta.calendar_uid = Some(2);
    let build = &mut tasks[1];
    build.meta.constraint_type = Some(TaskConstraintType::StartNoEarlierThan);
    build.meta.constraint_date = Some(date(2026, 10, 6));
    build.meta.deadline = Some(date(2026, 10, 9));
    build.is_manual = Some(true);
    build.actual_hours = Some(3.0);
    project.settings.preserved_source_xml = vec![
        PreservedXmlElement {
            element: "ExtendedAttribute".to_string(),
            xml: "<ExtendedAttribute><FieldID>188743731</FieldID><Value>Fabricated &amp; fine</Value></ExtendedAttribute>".to_string(),
            parent_kind: "task".to_string(),
            parent_uid: Some(2),
        },
        PreservedXmlElement {
            element: "ExtendedAttribute".to_string(),
            xml: "<ExtendedAttribute><FieldID>188743767</FieldID><Value>42.5</Value></ExtendedAttribute>".to_string(),
            parent_kind: "task".to_string(),
            parent_uid: Some(2),
        },
        PreservedXmlElement {
            element: "ExtendedAttribute".to_string(),
            xml: "<ExtendedAttribute><FieldID>205520904</FieldID><Value>Heavy</Value></ExtendedAttribute>".to_string(),
            parent_kind: "resource".to_string(),
            parent_uid: Some(5),
        },
    ];

    let bytes = candidate_copy(&project, &tasks, &resources, &assignments)
        .expect("candidate with calendars, constraints and custom fields");
    let reopened = alterion_mpp_parser::read_bytes(&bytes).expect("candidate reopens");
    let build = reopened
        .tasks
        .iter()
        .find(|task| task.uid == 2)
        .expect("Build row");
    assert_eq!(build.constraint, Some(Constraint::StartNoEarlierThan));
    assert_eq!(
        build.constraint_date,
        Some(date(2026, 10, 6).and_hms_opt(8, 0, 0).expect("start time"))
    );
    assert_eq!(
        build.deadline,
        Some(date(2026, 10, 9).and_hms_opt(17, 0, 0).expect("finish time"))
    );
    assert!(build.is_manual);
    assert_eq!(build.actual_work_minutes, Some(180));
    assert!(build.custom.contains(&(
        CustomField {
            kind: CustomKind::Text,
            number: 1
        },
        CustomValue::Text("Fabricated & fine".to_string())
    )));
    assert!(build.custom.contains(&(
        CustomField {
            kind: CustomKind::Number,
            number: 1
        },
        CustomValue::Number(42.5)
    )));

    let project_calendar = reopened
        .calendars
        .iter()
        .find(|calendar| calendar.uid == 1)
        .expect("project calendar");
    assert!(matches!(project_calendar.days[1], CalendarDay::Working(_)));
    let mut file = cfb::CompoundFile::open(std::io::Cursor::new(bytes)).expect("candidate is CFB");
    let calendar_data = cfb_stream(&mut file, "/   114/TBkndCal/Var2Data");
    let has_day = |start: u16, length: u16| {
        calendar_data.windows(60).any(|window| {
            u16::from_le_bytes([window[0], window[1]]) == 2
                && u16::from_le_bytes([window[2], window[3]]) == 1
                && u16::from_le_bytes([window[8], window[9]]) == start
                && u16::from_le_bytes([window[20], window[21]]) == length
        })
    };
    assert!(has_day(4500, 2400), "Monday 07:30-11:30 shift missing");
    assert!(has_day(5400, 600), "Site Monday 09:00-10:00 shift missing");
    let exception = project_calendar
        .exceptions
        .iter()
        .find(|exception| exception.from == date(2026, 10, 6))
        .expect("shutdown exception");
    assert_eq!(exception.to, date(2026, 10, 6));
    assert_eq!(exception.name.as_deref(), Some("Shutdown"));
    assert!(exception.shifts.is_empty());

    let site_calendar = reopened
        .calendars
        .iter()
        .find(|calendar| calendar.uid == 2)
        .expect("site calendar");
    assert_eq!(site_calendar.name.as_deref(), Some("Site"));
    let resource_calendar_uid = reopened.resources[0]
        .calendar_uid
        .expect("resource calendar link");
    let resource_calendar = reopened
        .calendars
        .iter()
        .find(|calendar| calendar.uid == resource_calendar_uid)
        .expect("resource calendar row");
    assert_eq!(resource_calendar.base_uid, Some(2));
    assert_eq!(resource_calendar.resource_uid, Some(5));
    let resource_custom = &reopened.resources[0].custom;
    assert!(resource_custom.contains(&(
        CustomField {
            kind: CustomKind::Text,
            number: 1
        },
        CustomValue::Text("Heavy".to_string())
    )));
}

#[test]
fn candidate_refuses_invalid_working_windows_instead_of_dropping_them() {
    let (mut project, tasks, resources, assignments) = sample();
    project.settings.working_windows = vec![WorkingWindow {
        weekday: Weekday::Monday,
        start_minute: 10 * 60,
        end_minute: 9 * 60,
    }];
    let error = candidate_copy(&project, &tasks, &resources, &assignments)
        .expect_err("an unrepresentable working window must fail the candidate");
    assert!(error.contains("not within one day"), "{error}");
}

#[test]
fn write_candidate_artifact_for_projectlibre_uat() {
    let (project, tasks, resources, assignments) = sample();
    let bytes = candidate_copy(&project, &tasks, &resources, &assignments)
        .expect("candidate bytes for ProjectLibre UAT");
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../target/mpp-candidate.mpp");
    if let Some(parent) = root.parent() {
        std::fs::create_dir_all(parent).expect("target dir");
    }
    std::fs::write(&root, &bytes).expect("write candidate mpp");
    assert!(bytes.len() > 512);
}

fn cfb_stream(file: &mut cfb::CompoundFile<std::io::Cursor<Vec<u8>>>, path: &str) -> Vec<u8> {
    use std::io::Read;
    let mut stream = file.open_stream(path).expect("stream exists");
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).expect("stream reads");
    bytes
}

fn stream_u32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().expect("four bytes"))
}

#[test]
fn candidate_has_projectlibre_compat_streams_after_post_processing() {
    let (project, tasks, resources, assignments) = sample();
    let bytes = candidate_copy(&project, &tasks, &resources, &assignments).expect("candidate");
    let mut file =
        cfb::CompoundFile::open(std::io::Cursor::new(bytes)).expect("candidate is CFB");

    for storage in ["/   214", "/   214/CVba"] {
        assert!(file.is_storage(storage), "missing storage {storage}");
    }
    for path in [
        "/   214/Props",
        "/   214/CV_iew/VarMeta",
        "/   214/CTable/FixedMeta",
        "/   214/CDrawing/Var2Data",
    ] {
        assert!(file.is_stream(path), "missing stream {path}");
    }
    for table in ["TBkndTask", "TBkndRsc", "TBkndAssn"] {
        let props = cfb_stream(&mut file, &format!("/   114/{table}/Props"));
        let key = 0x0440_0001u32.to_le_bytes();
        assert!(
            props.windows(4).any(|window| window == key),
            "{table}/Props lacks the custom-field slot"
        );
    }

    let assignment_meta = cfb_stream(&mut file, "/   114/TBkndAssn/VarMeta");
    assert_eq!(stream_u32(&assignment_meta, 8), 1, "one assignment var entry");
    assert_eq!(stream_u32(&assignment_meta, 24), 1, "assignment UID");
    assert_eq!(
        stream_u32(&assignment_meta, 24 + 8),
        0x0F40_0047,
        "assignment notes key"
    );

    let calendar_data = cfb_stream(&mut file, "/   114/TBkndCal/Var2Data");
    let mut working_day = [0u8; 60];
    working_day[0..2].copy_from_slice(&2u16.to_le_bytes());
    working_day[2..4].copy_from_slice(&2u16.to_le_bytes());
    working_day[8..10].copy_from_slice(&4800u16.to_le_bytes());
    working_day[10..12].copy_from_slice(&7800u16.to_le_bytes());
    working_day[20..22].copy_from_slice(&2400u16.to_le_bytes());
    working_day[24..26].copy_from_slice(&2400u16.to_le_bytes());
    assert!(
        calendar_data
            .windows(60)
            .any(|window| window == working_day),
        "calendar does not use the MPXJ/ProjectLibre day block layout"
    );
}

#[test]
fn task_row_ids_are_positive_unique_and_keep_input_order_for_nonconsecutive_uids() {
    let (project, mut tasks, resources, assignments) = sample();
    // Nonconsecutive contractor UIDs must not reorder display rows by UID.
    tasks[0].meta.source.source_uid = Some(100);
    tasks[1].meta.source.source_uid = Some(17);
    tasks[2].meta.source.source_uid = Some(402);
    let bytes = candidate_copy(&project, &tasks, &resources, &assignments)
        .expect("candidate with nonconsecutive UIDs");
    let reopened = alterion_mpp_parser::read_bytes(&bytes).expect("candidate reopens");
    let rows = reopened.ordered_tasks();
    let names: Vec<Option<&str>> = rows.iter().map(|task| task.name.as_deref()).collect();
    assert_eq!(names, vec![Some("Design"), Some("Build"), Some("Release gate")]);
    let ids: Vec<Option<u32>> = rows.iter().map(|task| task.id).collect();
    assert_eq!(ids, vec![Some(1), Some(2), Some(3)]);
    assert!(rows.iter().all(|task| task.id.unwrap_or(0) > 0));
    assert_eq!(rows.iter().map(|task| task.uid).collect::<Vec<_>>(), vec![100, 17, 402]);
    assert_eq!(rows[2].is_milestone, true);
    assert_ne!(rows[2].id, Some(0), "milestone row must not share the summary row ID 0");
}
