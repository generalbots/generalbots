use super::*;

use alterion_mpp_parser::{
    Booking, LinkKind, Plan, Predecessor, Properties, Resource as MppResource, Task as MppTask,
};
use chrono::{NaiveDate, NaiveDateTime};

fn at(year: i32, month: u32, day: u32) -> NaiveDateTime {
    let date = NaiveDate::from_ymd_opt(year, month, day).expect("valid fixture date");
    date.and_hms_opt(9, 0, 0).expect("valid fixture time")
}

fn at_time(
    year: i32,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
) -> NaiveDateTime {
    let date = NaiveDate::from_ymd_opt(year, month, day).expect("valid fixture date");
    date.and_hms_opt(hour, minute, 0)
        .expect("valid fixture time")
}

fn named<'a>(result: &'a ImportResult, name: &str) -> &'a ProjectTask {
    result
        .tasks
        .iter()
        .find(|task| task.name == name)
        .unwrap_or_else(|| panic!("missing imported task {name}"))
}

#[test]
fn uids_carry_relationships_and_hierarchy_independent_of_row_numbers() {
    let plan = Plan {
        properties: Properties {
            title: Some("Refit".to_string()),
            start: Some(at(2026, 1, 5)),
            minutes_per_day: Some(480),
            ..Properties::default()
        },
        tasks: vec![
            MppTask {
                uid: 1,
                id: Some(1),
                name: Some("Design".to_string()),
                outline_level: Some(1),
                start: Some(at(2026, 1, 5)),
                finish: Some(at(2026, 1, 6)),
                duration_minutes: Some(480),
                percent_complete: Some(50),
                predecessors: Vec::new(),
                ..MppTask::default()
            },
            MppTask {
                uid: 2,
                id: Some(2),
                name: Some("Build".to_string()),
                outline_level: Some(2),
                start: Some(at(2026, 1, 6)),
                finish: Some(at(2026, 1, 7)),
                duration_minutes: Some(960),
                predecessors: vec![Predecessor {
                    uid: 1,
                    kind: LinkKind::StartToStart,
                    lag_minutes: -480,
                }],
                ..MppTask::default()
            },
        ],
        resources: vec![MppResource {
            uid: 10,
            name: Some("Alice".to_string()),
            standard_rate: Some(10.0),
            ..MppResource::default()
        }],
        bookings: vec![Booking {
            task_uid: 1,
            resource_uid: 10,
            units: Some(0.5),
            ..Booking::default()
        }],
        calendars: Vec::new(),
        written_by: "MSProject.MPP14".to_string(),
        warnings: Vec::new(),
    };

    let service = ProjectImportService::new();
    let result = plan_to_import_result(&service, plan, &ImportOptions::default())
        .expect("the fixture plan maps");

    assert_eq!(result.project.name, "Refit");
    assert_eq!(result.stats.tasks_imported, 2);
    assert_eq!(result.stats.dependencies_imported, 1);
    assert_eq!(result.stats.resources_imported, 1);
    assert_eq!(result.stats.assignments_imported, 1);

    let design = &result.tasks[0];
    let build = &result.tasks[1];
    assert_eq!(design.wbs, "1");
    assert_eq!(build.wbs, "1.1");
    assert!(design.is_summary, "the parent row owns the deeper row");
    assert_eq!(design.task_type, TaskType::Summary);
    assert_eq!(build.parent_id, Some(design.id));

    // The edge follows source UID 1, not a display row number.
    assert_eq!(build.dependencies.len(), 1);
    assert_eq!(build.dependencies[0].predecessor_id, design.id);
    assert_eq!(build.dependencies[0].dependency_type, DependencyType::StartToStart);
    assert_eq!(build.dependencies[0].lag_days, -1);
    assert_eq!(build.dependencies[0].lag_working_ticks, Some(-4_800));

    assert_eq!(design.percent_complete, 50);
    assert_eq!(design.status, TaskStatus::InProgress);
    assert_eq!(result.assignments[0].units, 50.0);
    assert_eq!(
        result.assignments[0].meta.units_version,
        Some(RESOURCE_UNITS_PERCENT_VERSION)
    );
    assert!(design.assigned_to.contains(&result.assignments[0].resource_id));

    assert!(result
        .warnings
        .iter()
        .any(|warning| warning.code == "MPP_LOSSY_FIELDS"));
}

#[test]
fn missing_relationships_are_disclosed_instead_of_invented() {
    let plan = Plan {
        tasks: vec![MppTask {
            uid: 1,
            id: Some(1),
            name: Some("Design".to_string()),
            outline_level: Some(1),
            start: Some(at(2026, 1, 5)),
            finish: Some(at(2026, 1, 6)),
            duration_minutes: Some(480),
            predecessors: vec![Predecessor {
                uid: 99,
                kind: LinkKind::FinishToStart,
                lag_minutes: 0,
            }],
            ..MppTask::default()
        }],
        resources: Vec::new(),
        bookings: vec![Booking {
            task_uid: 1,
            resource_uid: 99,
            units: Some(1.0),
            ..Booking::default()
        }],
        ..Plan::default()
    };

    let service = ProjectImportService::new();
    let result = plan_to_import_result(&service, plan, &ImportOptions::default())
        .expect("the fixture plan maps");

    assert_eq!(result.stats.dependencies_imported, 0);
    assert_eq!(result.stats.assignments_imported, 0);
    assert!(result
        .warnings
        .iter()
        .any(|warning| warning.code == "MPP_PREDECESSOR_MISSING"));
    assert!(result
        .warnings
        .iter()
        .any(|warning| warning.code == "MPP_ASSIGNMENT_REF_MISSING"));
}

#[test]
fn a_task_without_a_name_is_skipped_and_named_by_uid() {
    let plan = Plan {
        tasks: vec![MppTask {
            uid: 7,
            start: Some(at(2026, 1, 5)),
            ..MppTask::default()
        }],
        ..Plan::default()
    };

    let service = ProjectImportService::new();
    let result = plan_to_import_result(&service, plan, &ImportOptions::default())
        .expect("the fixture plan maps");

    assert_eq!(result.stats.tasks_imported, 0);
    assert_eq!(result.stats.tasks_skipped, 1);
    assert!(result
        .warnings
        .iter()
        .any(|warning| warning.code == "MPP_TASK_NO_NAME" && warning.message.contains("UID 7")));
}

#[test]
fn a_plan_with_no_date_is_refused_instead_of_inventing_today() {
    let plan = Plan {
        tasks: vec![MppTask {
            uid: 1,
            name: Some("Undated".to_string()),
            ..MppTask::default()
        }],
        ..Plan::default()
    };

    let service = ProjectImportService::new();
    let error = plan_to_import_result(&service, plan, &ImportOptions::default())
        .expect_err("a plan with no real date must not create a project");

    assert!(error.contains("no dated task"), "{error}");
    assert!(error.contains("no project was created"), "{error}");
}

#[test]
fn fixture_uids_uid_zero_and_duplicate_names_survive_mpp_normalization() {
    let plan = Plan {
        properties: Properties {
            title: Some("Contractor Schedule MPP".to_string()),
            start: Some(at(2026, 9, 1)),
            minutes_per_day: Some(480),
            ..Properties::default()
        },
        tasks: vec![
            MppTask {
                uid: 0,
                id: Some(0),
                name: Some("Project summary".to_string()),
                outline_level: Some(0),
                ..MppTask::default()
            },
            MppTask {
                uid: 100,
                id: Some(1),
                name: Some("Construction".to_string()),
                outline_level: Some(1),
                start: Some(at(2026, 9, 1)),
                finish: Some(at(2026, 9, 30)),
                duration_minutes: Some(9600),
                ..MppTask::default()
            },
            MppTask {
                uid: 17,
                id: Some(2),
                name: Some("Inspection".to_string()),
                outline_level: Some(2),
                start: Some(at(2026, 9, 2)),
                finish: Some(at(2026, 9, 4)),
                duration_minutes: Some(1440),
                ..MppTask::default()
            },
            MppTask {
                uid: 402,
                id: Some(3),
                name: Some("Inspection".to_string()),
                outline_level: Some(2),
                start: Some(at(2026, 9, 3)),
                finish: Some(at(2026, 9, 8)),
                duration_minutes: Some(1920),
                predecessors: vec![Predecessor {
                    uid: 17,
                    kind: LinkKind::FinishToStart,
                    lag_minutes: 0,
                }],
                ..MppTask::default()
            },
            MppTask {
                uid: 9001,
                id: Some(4),
                name: Some("Commissioning".to_string()),
                outline_level: Some(2),
                start: Some(at(2026, 9, 28)),
                finish: Some(at(2026, 9, 30)),
                duration_minutes: Some(1440),
                ..MppTask::default()
            },
        ],
        written_by: "MSProject.MPP14".to_string(),
        ..Plan::default()
    };

    let service = ProjectImportService::new();
    let result = plan_to_import_result(&service, plan, &ImportOptions::default())
        .expect("the MPP fixture plan maps");

    assert!(result
        .warnings
        .iter()
        .any(|warning| warning.code == "MPP_SUMMARY_TASK_UID_ZERO"));
    assert_eq!(result.tasks.len(), 4);
    assert_eq!(result.stats.tasks_skipped, 1);
    let summary = result
        .tasks
        .iter()
        .find(|task| task.meta.source.source_uid == Some(100))
        .expect("summary UID 100");
    assert!(summary.is_summary);
    let inspection_17 = result
        .tasks
        .iter()
        .find(|task| task.meta.source.source_uid == Some(17))
        .expect("inspection UID 17");
    let inspection_402 = result
        .tasks
        .iter()
        .find(|task| task.meta.source.source_uid == Some(402))
        .expect("inspection UID 402");
    assert_eq!(inspection_17.name, "Inspection");
    assert_eq!(inspection_402.name, "Inspection");
    assert_ne!(inspection_17.id, inspection_402.id);
    let commissioning = result
        .tasks
        .iter()
        .find(|task| task.meta.source.source_uid == Some(9001))
        .expect("commissioning UID 9001");
    assert_eq!(commissioning.parent_id, Some(summary.id));
    assert_eq!(commissioning.meta.source.sibling_order, Some(2));
    assert_eq!(inspection_402.parent_id, Some(summary.id));
    assert_eq!(inspection_402.dependencies.len(), 1);
    assert_eq!(
        inspection_402.dependencies[0].predecessor_id,
        inspection_17.id
    );
}

#[test]
fn an_untitled_plan_gets_a_neutral_project_name() {
    let plan = Plan {
        tasks: vec![MppTask {
            uid: 1,
            name: Some("Design".to_string()),
            start: Some(at(2026, 1, 5)),
            ..MppTask::default()
        }],
        ..Plan::default()
    };

    let service = ProjectImportService::new();
    let result = plan_to_import_result(&service, plan, &ImportOptions::default())
        .expect("the plan maps");

    assert_eq!(result.project.name, "Imported Project");
}

#[test]
fn mpp_zero_duration_milestone_round_trip_keeps_gate_instants_durations_successor_and_report() {
    let a_start = at_time(2026, 9, 4, 9, 0);
    let a_finish = at_time(2026, 9, 4, 14, 0);
    let gate_at = at_time(2026, 9, 4, 14, 0);
    let b_start = at_time(2026, 9, 7, 8, 0);
    let b_finish = at_time(2026, 9, 7, 12, 0);
    let plan = Plan {
        properties: Properties {
            title: Some("Gate plan".to_string()),
            start: Some(a_start),
            finish: Some(b_finish),
            minutes_per_day: Some(480),
            ..Properties::default()
        },
        tasks: vec![
            MppTask {
                uid: 1,
                id: Some(1),
                name: Some("A".to_string()),
                outline_level: Some(1),
                start: Some(a_start),
                finish: Some(a_finish),
                duration_minutes: Some(240),
                ..MppTask::default()
            },
            MppTask {
                uid: 2,
                id: Some(2),
                name: Some("Approval Gate".to_string()),
                outline_level: Some(1),
                start: Some(gate_at),
                finish: Some(gate_at),
                duration_minutes: Some(0),
                is_milestone: true,
                is_summary: false,
                predecessors: vec![Predecessor {
                    uid: 1,
                    kind: LinkKind::FinishToStart,
                    lag_minutes: 0,
                }],
                ..MppTask::default()
            },
            MppTask {
                uid: 3,
                id: Some(3),
                name: Some("B".to_string()),
                outline_level: Some(1),
                start: Some(b_start),
                finish: Some(b_finish),
                duration_minutes: Some(240),
                predecessors: vec![Predecessor {
                    uid: 2,
                    kind: LinkKind::FinishToStart,
                    lag_minutes: 0,
                }],
                ..MppTask::default()
            },
        ],
        resources: Vec::new(),
        bookings: Vec::new(),
        written_by: "MSProject.MPP14".to_string(),
        warnings: Vec::new(),
        calendars: Vec::new(),
    };

    let service = ProjectImportService::new();
    let imported = plan_to_import_result(&service, plan, &ImportOptions::default())
        .expect("the MPP milestone plan maps");
    let a = named(&imported, "A");
    let gate = named(&imported, "Approval Gate");
    let b = named(&imported, "B");
    assert_eq!(a.duration_working_minutes, Some(240));
    assert_eq!(a.meta.start_datetime, Some(a_start));
    assert_eq!(a.meta.end_datetime, Some(a_finish));
    assert!(gate.is_milestone);
    assert_eq!(gate.task_type, TaskType::Milestone);
    assert_eq!(gate.duration_days, 0);
    assert_eq!(gate.duration_working_minutes, Some(0));
    assert_eq!(gate.meta.start_datetime, Some(gate_at));
    assert_eq!(gate.meta.end_datetime, Some(gate_at));
    assert_eq!(gate.dependencies.len(), 1);
    assert_eq!(gate.dependencies[0].predecessor_id, a.id);
    assert_eq!(
        gate.dependencies[0].dependency_type,
        DependencyType::FinishToStart
    );
    assert_eq!(b.duration_working_minutes, Some(240));
    assert_eq!(b.meta.start_datetime, Some(b_start));
    assert_eq!(b.meta.end_datetime, Some(b_finish));
    assert_eq!(b.dependencies[0].predecessor_id, gate.id);

    let schedule = crate::analysis::schedule::build_schedule_with_finish(
        &imported.tasks,
        &imported.project.settings,
        imported.project.start_date,
        imported.project.end_date,
    );
    assert_eq!(schedule.tasks[&gate.id].early_start, NaiveDate::from_ymd_opt(2026, 9, 4).expect("date"));
    assert_eq!(schedule.tasks[&gate.id].early_finish, NaiveDate::from_ymd_opt(2026, 9, 4).expect("date"));
    assert_eq!(schedule.tasks[&b.id].early_start, NaiveDate::from_ymd_opt(2026, 9, 7).expect("date"));
    assert_eq!(schedule.tasks[&b.id].early_finish, NaiveDate::from_ymd_opt(2026, 9, 7).expect("date"));
    assert_eq!(schedule.critical_path(), vec![a.id, gate.id, b.id]);

    // Save through the shared XML writer, then reopen it.
    let xml = crate::export::export_ms_project_xml(
        &imported.project,
        &imported.tasks,
        &imported.resources,
        &imported.assignments,
    )
    .expect("MS Project XML export");
    assert!(xml.contains("<Start>2026-09-04T14:00:00</Start>"));
    assert!(xml.contains("<Finish>2026-09-04T14:00:00</Finish>"));
    assert!(xml.contains("<Start>2026-09-07T08:00:00</Start>"));
    assert!(xml.contains("<Finish>2026-09-07T12:00:00</Finish>"));
    assert!(xml.contains("<Duration>PT0H</Duration>"));
    assert!(xml.contains("<Milestone>1</Milestone>"));
    let reopened = service
        .import(xml.as_bytes(), ImportOptions::default())
        .expect("saved XML reopens");
    let reopened_gate = named(&reopened, "Approval Gate");
    let reopened_b = named(&reopened, "B");
    assert_eq!(reopened_gate.meta.start_datetime, Some(gate_at));
    assert_eq!(reopened_gate.meta.end_datetime, Some(gate_at));
    assert_eq!(reopened_gate.duration_working_minutes, Some(0));
    assert_eq!(reopened_b.meta.start_datetime, Some(b_start));
    assert_eq!(reopened_b.meta.end_datetime, Some(b_finish));

    // Export JSON, reopen it, and read the executive milestone report.
    let json = crate::export::export_json(&reopened.project, &reopened.tasks);
    let exported: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");
    let exported_tasks = exported["tasks"].as_array().expect("exported tasks");
    let exported_gate = exported_tasks
        .iter()
        .find(|task| task["name"].as_str() == Some("Approval Gate"))
        .expect("exported gate");
    assert_eq!(
        exported_gate["start_datetime"],
        serde_json::json!("2026-09-04T14:00:00")
    );
    assert_eq!(
        exported_gate["end_datetime"],
        serde_json::json!("2026-09-04T14:00:00")
    );
    assert_eq!(exported_gate["duration_working_minutes"], serde_json::json!(0));
    let exported_b = exported_tasks
        .iter()
        .find(|task| task["name"].as_str() == Some("B"))
        .expect("exported B");
    assert_eq!(
        exported_b["end_datetime"],
        serde_json::json!("2026-09-07T12:00:00")
    );
    let reimported = service
        .import(
            json.as_bytes(),
            ImportOptions {
                format: crate::import::ImportFormat::Json,
                ..ImportOptions::default()
            },
        )
        .expect("saved JSON reopens");
    let json_a = named(&reimported, "A");
    let json_gate = named(&reimported, "Approval Gate");
    let json_b = named(&reimported, "B");
    assert_eq!(json_gate.meta.start_datetime, Some(gate_at));
    assert_eq!(json_gate.meta.end_datetime, Some(gate_at));
    assert_eq!(json_gate.duration_working_minutes, Some(0));
    assert_eq!(json_b.meta.end_datetime, Some(b_finish));
    assert_eq!(json_gate.dependencies[0].predecessor_id, json_a.id);
    assert_eq!(json_b.dependencies[0].predecessor_id, json_gate.id);

    let report = crate::milestone_report::build_executive_milestone_report(
        &reimported.project,
        &reimported.tasks,
    );
    let row = report
        .milestones
        .iter()
        .find(|row| row.name == "Approval Gate")
        .expect("executive milestone report row");
    assert_eq!(row.start_datetime, Some(gate_at));
    assert_eq!(row.finish_datetime, Some(gate_at));
    assert_eq!(row.duration_working_minutes, Some(0));
    assert_eq!(row.duration_days, 0);
    assert!(row.is_critical);
    assert_eq!(row.successor_finish_date, Some(NaiveDate::from_ymd_opt(2026, 9, 7).expect("date")));
    assert_eq!(row.successor_finish_datetime, Some(b_finish));
    let markdown =
        crate::milestone_report::export_executive_milestone_report_markdown(&report);
    assert!(markdown.contains("Executive milestone report"));
    assert!(markdown.contains("Approval Gate"));
    assert!(markdown.contains("2026-09-04T14:00:00"));
    assert!(markdown.contains("2026-09-07T12:00:00"));
}

#[test]
fn native_custom_fields_survive_mpp_import_and_candidate_export() {
    use alterion_mpp_parser::{CustomField, CustomKind, CustomValue};
    use crate::types::{PRESERVED_PARENT_RESOURCE, PRESERVED_PARENT_TASK};

    let plan = Plan {
        properties: Properties {
            title: Some("Custom field plan".to_string()),
            start: Some(at(2026, 5, 4)),
            minutes_per_day: Some(480),
            ..Properties::default()
        },
        tasks: vec![MppTask {
            uid: 7,
            id: Some(1),
            name: Some("Commission".to_string()),
            outline_level: Some(1),
            start: Some(at(2026, 5, 4)),
            finish: Some(at(2026, 5, 5)),
            duration_minutes: Some(480),
            custom: vec![
                (
                    CustomField { kind: CustomKind::Text, number: 1 },
                    CustomValue::Text("Fabricated <A&B>".to_string()),
                ),
                (
                    CustomField { kind: CustomKind::Number, number: 1 },
                    CustomValue::Number(42.5),
                ),
                (
                    CustomField { kind: CustomKind::Duration, number: 1 },
                    CustomValue::Duration(90),
                ),
            ],
            ..MppTask::default()
        }],
        resources: vec![MppResource {
            uid: 11,
            name: Some("Engineer".to_string()),
            custom: vec![(
                CustomField { kind: CustomKind::Text, number: 1 },
                CustomValue::Text("Heavy".to_string()),
            )],
            ..MppResource::default()
        }],
        ..Plan::default()
    };

    let service = ProjectImportService::new();
    let result = plan_to_import_result(&service, plan, &ImportOptions::default())
        .expect("the plan maps");
    assert_eq!(result.stats.custom_fields_imported, 4);
    assert_eq!(result.project.settings.preserved_source_xml.len(), 4);
    assert!(result.project.settings.preserved_source_xml.iter().any(|element| {
        element.parent_kind == PRESERVED_PARENT_TASK
            && element.parent_uid == Some(7)
            && element.xml.contains("<FieldID>188743731</FieldID>")
            && element.xml.contains("Fabricated &lt;A&amp;B&gt;")
    }));
    assert!(result.project.settings.preserved_source_xml.iter().any(|element| {
        element.parent_kind == PRESERVED_PARENT_RESOURCE
            && element.parent_uid == Some(11)
            && element.xml.contains("<Value>Heavy</Value>")
    }));

    let bytes = crate::export::mpp_writer::candidate_copy(
        &result.project,
        &result.tasks,
        &result.resources,
        &result.assignments,
    )
    .expect("candidate bytes from imported plan");
    let reopened = alterion_mpp_parser::read_bytes(&bytes).expect("candidate reopens");
    let task = reopened.tasks.iter().find(|task| task.uid == 7).expect("task");
    assert!(task.custom.contains(&(
        CustomField { kind: CustomKind::Text, number: 1 },
        CustomValue::Text("Fabricated <A&B>".to_string())
    )));
    assert!(task.custom.contains(&(
        CustomField { kind: CustomKind::Number, number: 1 },
        CustomValue::Number(42.5)
    )));
    assert!(task.custom.contains(&(
        CustomField { kind: CustomKind::Duration, number: 1 },
        CustomValue::Duration(90)
    )));
    let resource = reopened.resources.iter().find(|resource| resource.uid == 11).expect("resource");
    assert!(resource.custom.contains(&(
        CustomField { kind: CustomKind::Text, number: 1 },
        CustomValue::Text("Heavy".to_string())
    )));
}

#[test]
fn mpp_plan_refuses_more_than_ten_thousand_tasks_before_storage() {
    let limit = crate::import::MAX_IMPORT_TASKS;
    let plan = Plan {
        properties: Properties {
            title: Some("Over-limit MPP".to_string()),
            start: Some(at(2026, 1, 5)),
            minutes_per_day: Some(480),
            ..Properties::default()
        },
        tasks: (0..=limit)
            .map(|index| MppTask {
                uid: (index + 1) as u32,
                id: Some((index + 1) as u32),
                name: Some(format!("Task {}", index + 1)),
                outline_level: Some(1),
                start: Some(at(2026, 1, 5)),
                finish: Some(at(2026, 1, 6)),
                duration_minutes: Some(480),
                ..MppTask::default()
            })
            .collect(),
        written_by: "MSProject.MPP14".to_string(),
        ..Plan::default()
    };

    let service = ProjectImportService::new();
    let error = plan_to_import_result(&service, plan, &ImportOptions::default())
        .expect_err("10,001 decoded tasks must be refused before any storage");
    assert!(error.contains("Import refused"), "{error}");
    assert!(error.contains("tasks"), "{error}");
    assert!(error.contains(&limit.to_string()), "{error}");
    assert!(error.contains(&(limit + 1).to_string()), "{error}");
}
