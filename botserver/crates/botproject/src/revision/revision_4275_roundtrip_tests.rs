//! #4275 — restart, two-export round trips and enabled reader/writer checks.
use std::collections::{BTreeMap, HashSet};

use uuid::Uuid;

use crate::export::{
    capabilities_json, export_csv, export_json, export_mpp_copy, export_ms_project_xml,
    is_native_mpp_payload, mpp_save_preflight,
};
use crate::import::{ImportFormat, ImportOptions, ImportResult, ProjectImportService};

use super::revision_4275_fixture_tests::*;

#[test]
fn restart_and_two_xml_and_json_exports_keep_structure_and_identity() {
    let mut imported = import_xml(REVISION_A);
    record_local_actuals(
        imported
            .tasks
            .iter_mut()
            .find(|task| task.meta.source.source_uid == Some(402))
            .expect("UID 402"),
    );

    let restored = simulate_restart(
        &imported.project,
        &imported.tasks,
        &imported.resources,
        &imported.assignments,
    );
    assert_eq!(restored.revision, 1);
    assert_eq!(restored.projects.len(), 1);
    let project = &restored.projects[0];
    assert_eq!(
        project.settings.source_plan_id.as_deref(),
        Some("plan-4275-alpha")
    );
    let restored_import = ImportResult {
        project: project.clone(),
        tasks: restored.tasks.clone(),
        resources: restored.resources.clone(),
        assignments: restored.assignments.clone(),
        warnings: Vec::new(),
        errors: Vec::new(),
        stats: imported.stats.clone(),
    };
    assert_eq!(
        task_identity(&restored_import),
        task_identity(&imported),
        "restart keeps task IDs, parents, sibling order, WBS and local actuals"
    );
    let restored_402 = task_by_uid(&restored.tasks, 402);
    assert_eq!(restored_402.actual_hours, Some(6.0));
    assert_eq!(restored_402.percent_complete, 25);
    assert_eq!(restored_402.actual_work.len(), 1);

    let xml_first = export_ms_project_xml(
        project,
        &restored.tasks,
        &restored.resources,
        &restored.assignments,
    )
    .expect("MS Project XML export");
    assert!(xml_first.contains("<SourcePlanId>plan-4275-alpha</SourcePlanId>"));
    assert!(xml_first.contains("<SourcePlanUID>5001</SourcePlanUID>"));
    assert!(xml_first.contains("<UID>402</UID>"));
    assert!(xml_first.contains("<UID>9001</UID>"));
    let position_1_2 = xml_first.find("<WBS>1.2</WBS>").expect("WBS 1.2 exported");
    let position_1_10 = xml_first
        .find("<WBS>1.10</WBS>")
        .expect("WBS 1.10 exported");
    assert!(position_1_2 < position_1_10, "1.2 must precede 1.10");

    let xml_second_import = import_xml(&xml_first);
    assert_eq!(task_identity(&xml_second_import), task_identity(&imported));
    assert_eq!(
        task_uids_in_order(&xml_second_import.tasks),
        task_uids_in_order(&imported.tasks)
    );
    assert_eq!(xml_second_import.resources.len(), 1);
    assert_eq!(
        xml_second_import.resources[0].meta.source.source_uid,
        Some(7)
    );
    assert_eq!(xml_second_import.assignments.len(), 1);
    assert_eq!(
        xml_second_import.assignments[0].meta.source.source_uid,
        Some(70)
    );

    let xml_second = export_ms_project_xml(
        &xml_second_import.project,
        &xml_second_import.tasks,
        &xml_second_import.resources,
        &xml_second_import.assignments,
    )
    .expect("MS Project XML export");
    let xml_third_import = import_xml(&xml_second);
    assert_eq!(
        task_identity(&xml_third_import),
        task_identity(&xml_second_import),
        "second XML export keeps identity and hierarchy"
    );
    assert_eq!(
        task_uids_in_order(&xml_third_import.tasks),
        task_uids_in_order(&xml_second_import.tasks)
    );

    let json_first = export_json(project, &restored.tasks);
    let json_import = import_format(&json_first, ImportFormat::Json);
    assert_eq!(
        json_import.project.settings.source_plan_id.as_deref(),
        Some("plan-4275-alpha")
    );
    assert_eq!(json_import.project.settings.source_plan_uid, Some(5001));
    assert_eq!(task_identity(&json_import), task_identity(&imported));
    assert_eq!(task_by_uid(&json_import.tasks, 402).actual_hours, Some(6.0));
    assert_eq!(
        task_by_uid(&json_import.tasks, 9001).parent_id,
        Some(task_by_uid(&json_import.tasks, 100).id)
    );

    let json_second = export_json(&json_import.project, &json_import.tasks);
    let json_again = import_format(&json_second, ImportFormat::Json);
    assert_eq!(
        task_identity(&json_again),
        task_identity(&json_import),
        "second JSON export keeps identity and hierarchy"
    );
    assert_eq!(
        task_uids_in_order(&json_again.tasks),
        task_uids_in_order(&json_import.tasks)
    );

    let mut unordered = restored.tasks.clone();
    for task in &mut unordered {
        task.meta.source.sibling_order = None;
    }
    unordered.reverse();
    let numeric_xml = export_ms_project_xml(
        project,
        &unordered,
        &restored.resources,
        &restored.assignments,
    )
    .expect("MS Project XML export");
    let numeric_1_2 = numeric_xml.find("<WBS>1.2</WBS>").expect("WBS 1.2");
    let numeric_1_10 = numeric_xml.find("<WBS>1.10</WBS>").expect("WBS 1.10");
    assert!(
        numeric_1_2 < numeric_1_10,
        "numeric WBS fallback must place 1.2 before 1.10"
    );
}

#[test]
fn enabled_native_readers_and_writers_are_exercised_or_refused_explicitly() {
    let capabilities = capabilities_json();
    assert_eq!(capabilities["import"]["xml"]["read"], serde_json::json!(true));
    assert_eq!(capabilities["import"]["xml"]["write"], serde_json::json!(true));
    assert_eq!(capabilities["import"]["mpp"]["read"], serde_json::json!(true));
    assert_eq!(capabilities["import"]["mpp"]["write"], serde_json::json!(false));
    assert_eq!(capabilities["export"]["xml"]["write"], serde_json::json!(true));
    assert_eq!(capabilities["export"]["mpp"]["write"], serde_json::json!(false));
    assert_eq!(capabilities["export"]["csv"]["read"], serde_json::json!(true));
    assert_eq!(capabilities["export"]["csv"]["write"], serde_json::json!(true));
    assert_eq!(capabilities["export"]["json"]["read"], serde_json::json!(true));
    assert_eq!(capabilities["export"]["json"]["write"], serde_json::json!(true));

    let imported = import_xml(REVISION_A);
    let preflight = mpp_save_preflight(
        &imported.project,
        &imported.tasks,
        &imported.resources,
        true,
    );
    assert!(!preflight.native_write_available);
    assert!(!preflight.destructive_overwrite_allowed);
    let write_error = export_mpp_copy(
        imported.project.id,
        &imported.project,
        &imported.tasks,
        &imported.resources,
        &imported.assignments,
    )
    .expect_err("native MPP write is disabled");
    assert_eq!(write_error.error, "unsupported_format");
    assert!(write_error.read_supported);
    assert!(!write_error.write_supported);
    assert!(write_error.message.contains("XML"));
    assert!(!is_native_mpp_payload(REVISION_A.as_bytes()));

    let mpp_error = ProjectImportService::new()
        .import(
            REVISION_A.as_bytes(),
            ImportOptions {
                format: ImportFormat::MsProjectMpp,
                ..ImportOptions::default()
            },
        )
        .err()
        .expect("XML renamed as MPP must be refused");
    assert!(mpp_error.contains("compound document"), "{mpp_error}");
    assert!(mpp_error.contains("No project was created"), "{mpp_error}");

    let csv = export_csv(&imported.project, &imported.tasks);
    let csv_first = import_format(&csv, ImportFormat::Csv);
    let csv_second = import_format(&csv, ImportFormat::Csv);
    assert_eq!(csv_first.tasks.len(), imported.tasks.len());
    assert_eq!(csv_first.tasks[0].name, "Construction");
    let csv_first_ids: HashSet<Uuid> = csv_first.tasks.iter().map(|task| task.id).collect();
    assert_eq!(csv_first.project.settings.source_plan_id, None);
    assert!(csv_second
        .tasks
        .iter()
        .all(|task| !csv_first_ids.contains(&task.id)));

    let project_ids: BTreeMap<i64, Uuid> = imported
        .tasks
        .iter()
        .filter_map(|task| task.meta.source.source_uid.map(|uid| (uid, task.id)))
        .collect();
    assert_eq!(project_ids.len(), 13);
    assert_eq!(
        project_ids.get(&402).copied(),
        Some(task_by_uid(&imported.tasks, 402).id)
    );
}
