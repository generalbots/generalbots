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


#[test]
fn write_full_candidate_artifact_for_projectlibre_uat() {
    let (mut project, mut tasks, mut resources, mut assignments) = sample();
    project.name = "Round Trip Verification".to_string();
    project.start_date = date(2026, 10, 5);
    project.end_date = Some(date(2026, 10, 9));
    project.settings.hours_per_day = 8.0;
    project.settings.project_start_datetime = Some(date(2026, 10, 5).and_hms_opt(8, 0, 0).expect("time"));
    project.settings.project_finish_datetime = Some(date(2026, 10, 9).and_hms_opt(17, 0, 0).expect("time"));

    tasks[0].name = "Renamed Design".to_string();
    tasks[0].outline_level = 1;
    tasks[0].is_summary = false;
    tasks[0].duration_days = 2;
    tasks[0].duration_working_minutes = Some(960);
    tasks[0].start_date = date(2026, 10, 5);
    tasks[0].end_date = date(2026, 10, 6);
    tasks[0].percent_complete = 50;
    tasks[0].actual_start = Some(date(2026, 10, 5));
    tasks[0].actual_finish = Some(date(2026, 10, 5));
    tasks[0].actual_hours = Some(8.0);
    tasks[0].estimated_hours = Some(16.0);
    tasks[0].cost = Some(1000.0);
    tasks[0].fixed_cost = Some(50.0);
    tasks[0].notes = Some("Renamed task note".to_string());

    tasks[1].outline_level = 1;
    tasks[1].duration_days = 2;
    tasks[1].duration_working_minutes = Some(960);
    tasks[1].start_date = date(2026, 10, 7);
    tasks[1].end_date = date(2026, 10, 8);
    tasks[1].dependencies[0].lag_working_ticks = Some(-4_800);

    tasks[2].outline_level = 1;
    tasks[2].start_date = date(2026, 10, 9);
    tasks[2].end_date = date(2026, 10, 9);
    tasks[2].dependencies[0].lag_working_ticks = Some(2_400);

    let mut phase = tasks[0].clone();
    phase.id = Uuid::from_u128(80);
    phase.name = "Phase".to_string();
    phase.wbs = "4".to_string();
    phase.outline_level = 1;
    phase.is_summary = true;
    phase.duration_days = 3;
    phase.duration_working_minutes = Some(1440);
    phase.start_date = date(2026, 10, 5);
    phase.end_date = date(2026, 10, 7);
    phase.percent_complete = 0;
    phase.actual_start = None;
    phase.actual_finish = None;
    phase.actual_hours = None;
    phase.cost = None;
    phase.fixed_cost = None;
    phase.notes = None;
    phase.is_milestone = false;
    phase.dependencies.clear();
    phase.meta.source.source_uid = Some(4);
    let mut survey = tasks[0].clone();
    survey.id = Uuid::from_u128(81);
    survey.name = "Survey".to_string();
    survey.wbs = "4.1".to_string();
    survey.outline_level = 2;
    survey.is_summary = false;
    survey.duration_days = 1;
    survey.duration_working_minutes = Some(480);
    survey.start_date = date(2026, 10, 5);
    survey.end_date = date(2026, 10, 5);
    survey.percent_complete = 0;
    survey.actual_start = None;
    survey.actual_finish = None;
    survey.actual_hours = None;
    survey.cost = None;
    survey.fixed_cost = None;
    survey.notes = None;
    survey.is_milestone = false;
    survey.dependencies.clear();
    survey.meta.source.source_uid = Some(5);
    tasks.push(phase);
    tasks.push(survey);

    resources[0].max_units = 100.0;
    resources[0].standard_rate = Some(125.0);
    let mut second = resources[0].clone();
    second.id = Uuid::from_u128(76);
    second.name = "Diver".to_string();
    second.max_units = 50.0;
    second.standard_rate = Some(80.0);
    second.meta.source.source_uid = Some(6);
    resources.push(second);

    let mut second_assignment = assignments[0].clone();
    second_assignment.id = Uuid::from_u128(77);
    second_assignment.task_id = tasks[0].id;
    second_assignment.units = 100.0;
    second_assignment.work_hours = 16.0;
    second_assignment.start_date = date(2026, 10, 5);
    second_assignment.end_date = date(2026, 10, 6);
    second_assignment.cost = 2000.0;
    second_assignment.meta.source.source_uid = Some(2);
    assignments.push(second_assignment);

    let mut third_assignment = assignments[0].clone();
    third_assignment.id = Uuid::from_u128(78);
    third_assignment.resource_id = Uuid::from_u128(76);
    third_assignment.units = 25.0;
    third_assignment.work_hours = 2.0;
    third_assignment.cost = 160.0;
    third_assignment.meta.source.source_uid = Some(3);
    assignments.push(third_assignment);

    project.baselines = vec![ProjectBaselineSlot {
        slot: 0,
        name: "Baseline".to_string(),
        revisions: vec![BaselineRevision {
            id: Uuid::from_u128(79),
            revision: 1,
            author: "Planner".to_string(),
            reason: "Approved baseline".to_string(),
            approval: BaselineApproval {
                approved: true,
                approved_by: "Owner".to_string(),
                approver_id: None,
                approved_at: Utc::now(),
                effective_at: Utc::now(),
            },
            captured_at: Utc::now(),
            project_start: date(2026, 10, 5),
            project_finish: Some(date(2026, 10, 9)),
            currency: "USD".to_string(),
            tasks: tasks
                .iter()
                .enumerate()
                .map(|(index, task)| BaselineTask {
                    task_id: task.id,
                    name: task.name.clone(),
                    wbs: task.wbs.clone(),
                    outline_level: task.outline_level,
                    start_date: task.start_date,
                    end_date: task.end_date,
                    duration_days: task.duration_days,
                    duration_working_minutes: task.duration_working_minutes,
                    work_hours: 8.0 * (index as f32 + 1.0),
                    actual_hours: 4.0,
                    cost: 100.0 * (index as f64 + 1.0),
                    percent_complete: 10,
                    is_summary: task.is_summary,
                    is_milestone: task.is_milestone,
                    time_phased: Vec::new(),
                })
                .collect(),
            assignments: Vec::new(),
        }],
    }];

    let bytes = candidate_copy(&project, &tasks, &resources, &assignments)
        .expect("full candidate bytes for ProjectLibre UAT");
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../target/mpp-candidate-full.mpp");
    if let Some(parent) = root.parent() {
        std::fs::create_dir_all(parent).expect("target dir");
    }
    std::fs::write(&root, &bytes).expect("write full candidate mpp");
    assert!(bytes.len() > 512);
}
