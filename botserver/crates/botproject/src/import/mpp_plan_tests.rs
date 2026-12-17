use super::*;

use alterion_mpp_parser::{
    Booking, LinkKind, Plan, Predecessor, Properties, Resource as MppResource, Task as MppTask,
};
use chrono::{NaiveDate, NaiveDateTime};

fn at(year: i32, month: u32, day: u32) -> NaiveDateTime {
    let date = NaiveDate::from_ymd_opt(year, month, day).expect("valid fixture date");
    date.and_hms_opt(9, 0, 0).expect("valid fixture time")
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
        }],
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
