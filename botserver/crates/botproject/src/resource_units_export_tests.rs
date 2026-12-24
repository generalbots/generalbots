//! P06 — export-boundary refusal for unknown resource unit scaling versions.
use super::*;

use crate::export::export_ms_project_xml;
use crate::import::{ImportFormat, ImportOptions, ImportResult, ProjectImportService};

const FIXTURE: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>P06 export boundary</Name>
  <StartDate>2026-09-01T08:00:00</StartDate>
  <FinishDate>2026-09-01T17:00:00</FinishDate>
  <MinutesPerDay>480</MinutesPerDay>
  <Tasks>
    <Task>
      <UID>1</UID>
      <Name>Build</Name>
      <WBS>1</WBS>
      <OutlineLevel>1</OutlineLevel>
      <Start>2026-09-01T08:00:00</Start>
      <Finish>2026-09-01T17:00:00</Finish>
      <Duration>PT8H</Duration>
    </Task>
  </Tasks>
  <Resources>
    <Resource>
      <UID>7</UID>
      <Name>Crew</Name>
      <Type>1</Type>
      <MaxUnits>0.5</MaxUnits>
    </Resource>
  </Resources>
  <Assignments>
    <Assignment>
      <UID>3</UID>
      <TaskUID>1</TaskUID>
      <ResourceUID>7</ResourceUID>
      <Units>0.5</Units>
      <Work>PT4H</Work>
    </Assignment>
  </Assignments>
</Project>"#;

fn import_xml(xml: &str) -> ImportResult {
    ProjectImportService::new()
        .import(
            xml.as_bytes(),
            ImportOptions {
                format: ImportFormat::MsProjectXml,
                ..ImportOptions::default()
            },
        )
        .expect("fixture imports")
}

fn import_fixture() -> ImportResult {
    import_xml(FIXTURE)
}

fn export(
    project: &Project,
    tasks: &[ProjectTask],
    resources: &[Resource],
    assignments: &[ResourceAssignment],
) -> Result<String, crate::export::ExportError> {
    export_ms_project_xml(project, tasks, resources, assignments)
}

#[test]
fn checked_xml_unit_conversions_refuse_unknown_versions() {
    let imported = import_fixture();
    let project = &imported.project;
    let resource = &imported.resources[0];
    let assignment = &imported.assignments[0];
    assert_eq!(resource.meta.source.source_uid, Some(7));
    assert_eq!(assignment.meta.source.source_uid, Some(3));
    assert_close_unit(
        resource_xml_max_units(resource, &project.settings).expect("known work resource"),
        0.5,
        "resource MaxUnits",
    );
    assert_close_unit(
        assignment_xml_units(assignment, ResourceType::Work, &project.settings)
            .expect("known work assignment"),
        0.5,
        "assignment Units",
    );
    assert_close_unit(
        baseline_assignment_xml_units(50.0, ResourceType::Work, &project.settings)
            .expect("known baseline units"),
        0.5,
        "baseline Units",
    );
    assert_close_unit(
        resource_capacity_fraction_checked(resource, &project.settings).expect("known capacity"),
        0.5,
        "resource capacity",
    );
    assert_close_unit(
        assignment_fraction_checked(assignment, resource, &project.settings)
            .expect("known assignment fraction"),
        0.5,
        "assignment fraction",
    );

    let mut unknown_project = project.clone();
    unknown_project.settings.resource_units_version = 9;
    assert_eq!(
        resource_xml_max_units(resource, &unknown_project.settings)
            .expect_err("unknown project version refused")
            .project_version,
        9
    );
    assert_eq!(
        assignment_xml_units(assignment, ResourceType::Work, &unknown_project.settings)
            .expect_err("unknown project version refused")
            .project_version,
        9
    );
    assert_eq!(
        baseline_assignment_xml_units(50.0, ResourceType::Work, &unknown_project.settings)
            .expect_err("unknown project version refused")
            .project_version,
        9
    );
    assert!(resource_capacity_fraction_checked(resource, &unknown_project.settings).is_err());
    assert!(assignment_fraction_checked(assignment, resource, &unknown_project.settings).is_err());

    let mut unknown_resource = resource.clone();
    unknown_resource.meta.units_version = Some(9);
    assert_eq!(
        resource_xml_max_units(&unknown_resource, &project.settings)
            .expect_err("unknown resource version refused")
            .record_version,
        Some(9)
    );
    let mut unknown_assignment = assignment.clone();
    unknown_assignment.meta.units_version = Some(9);
    assert_eq!(
        assignment_xml_units(&unknown_assignment, ResourceType::Work, &project.settings)
            .expect_err("unknown assignment version refused")
            .record_version,
        Some(9)
    );
}

#[test]
fn xml_export_refuses_unknown_project_resource_and_assignment_versions() {
    let imported = import_fixture();
    let baseline = export(
        &imported.project,
        &imported.tasks,
        &imported.resources,
        &imported.assignments,
    )
    .expect("known versions export");
    assert!(baseline.contains("<MaxUnits>0.5</MaxUnits>"));
    assert!(baseline.contains("<Units>0.5</Units>"));

    let mut unknown_project = imported.project.clone();
    unknown_project.settings.resource_units_version = 9;
    let error = export(
        &unknown_project,
        &imported.tasks,
        &imported.resources,
        &imported.assignments,
    )
    .expect_err("unknown project scaling cannot export");
    assert_eq!(error.code(), "resource_units_unknown");
    assert_eq!(error.entity(), "project");
    assert_eq!(error.units_error().project_version, 9);
    assert!(error.to_string().contains("unknown resource unit scaling version"));

    let mut unknown_resource_units = imported.resources.clone();
    unknown_resource_units[0].meta.units_version = Some(9);
    let error = export(
        &imported.project,
        &imported.tasks,
        &unknown_resource_units,
        &imported.assignments,
    )
    .expect_err("unknown resource scaling cannot export");
    assert_eq!(error.code(), "resource_units_unknown");
    assert_eq!(error.entity(), "resource");
    assert_eq!(error.source_uid(), Some(7));
    assert_eq!(error.units_error().record_version, Some(9));
    assert!(error.to_string().contains("Crew"));

    let mut unknown_assignment_units = imported.assignments.clone();
    unknown_assignment_units[0].meta.units_version = Some(9);
    let error = export(
        &imported.project,
        &imported.tasks,
        &imported.resources,
        &unknown_assignment_units,
    )
    .expect_err("unknown assignment scaling cannot export");
    assert_eq!(error.code(), "resource_units_unknown");
    assert_eq!(error.entity(), "assignment");
    assert_eq!(error.source_uid(), Some(3));
    assert_eq!(error.units_error().record_version, Some(9));

    // Even an assignment whose Units tag would be omitted must refuse unknown
    // provenance instead of exporting a valid-looking document without Units.
    unknown_assignment_units[0].meta.units_present = Some(false);
    let error = export(
        &imported.project,
        &imported.tasks,
        &imported.resources,
        &unknown_assignment_units,
    )
    .expect_err("unknown hidden assignment scaling cannot export");
    assert_eq!(error.entity(), "assignment");
}

#[test]
fn snapshot_reading_preserves_unknown_versions_while_legacy_stays_lenient() {
    let imported = import_fixture();

    // Unknown project version survives snapshot hydration; it is not silently
    // rewritten to percent provenance and cannot be exported.
    let mut projects = vec![imported.project.clone()];
    projects[0].settings.resource_units_version = 9;
    let mut resources = imported.resources.clone();
    resources[0].max_units = 50.0;
    resources[0].meta.units_version = Some(RESOURCE_UNITS_PERCENT_VERSION);
    let mut assignments = imported.assignments.clone();
    assignments[0].units = 50.0;
    assignments[0].meta.units_version = Some(RESOURCE_UNITS_PERCENT_VERSION);
    normalize_snapshot_units(&mut projects, &mut resources, &mut assignments);
    assert_eq!(projects[0].settings.resource_units_version, 9);
    assert_eq!(resources[0].max_units, 50.0);
    assert_eq!(
        resources[0].meta.units_version,
        Some(RESOURCE_UNITS_PERCENT_VERSION)
    );
    assert_eq!(assignments[0].units, 50.0);
    assert_eq!(assignments[0].meta.units_version, Some(RESOURCE_UNITS_PERCENT_VERSION));
    let error = export(
        &projects[0],
        &imported.tasks,
        &resources,
        &assignments,
    )
    .expect_err("hydrated unknown project version cannot export");
    assert_eq!(error.entity(), "project");
    assert_eq!(error.units_error().project_version, 9);

    // Unknown record provenance survives even when the project version is known.
    let mut projects = vec![imported.project.clone()];
    projects[0].settings.resource_units_version = RESOURCE_UNITS_PERCENT_VERSION;
    let mut resources = imported.resources.clone();
    resources[0].max_units = 50.0;
    resources[0].meta.units_version = Some(9);
    let mut assignments = imported.assignments.clone();
    assignments[0].units = 50.0;
    assignments[0].meta.units_version = Some(RESOURCE_UNITS_PERCENT_VERSION);
    normalize_snapshot_units(&mut projects, &mut resources, &mut assignments);
    assert_eq!(
        projects[0].settings.resource_units_version,
        RESOURCE_UNITS_PERCENT_VERSION
    );
    assert_eq!(resources[0].max_units, 50.0);
    assert_eq!(resources[0].meta.units_version, Some(9));
    let error = export(
        &projects[0],
        &imported.tasks,
        &resources,
        &assignments,
    )
    .expect_err("hydrated unknown resource version cannot export");
    assert_eq!(error.entity(), "resource");
    assert_eq!(error.source_uid(), Some(7));
    assert_eq!(error.units_error().record_version, Some(9));

    // Legacy unversioned snapshots still normalize leniently and export once
    // they carry known percent provenance.
    let mut projects = vec![imported.project.clone()];
    projects[0].settings.resource_units_version = RESOURCE_UNITS_LEGACY_VERSION;
    let mut resources = imported.resources.clone();
    resources[0].max_units = 1.0;
    resources[0].meta.units_version = None;
    let mut assignments = imported.assignments.clone();
    assignments[0].units = 1.0;
    assignments[0].meta.units_version = None;
    normalize_snapshot_units(&mut projects, &mut resources, &mut assignments);
    assert_eq!(
        projects[0].settings.resource_units_version,
        RESOURCE_UNITS_PERCENT_VERSION
    );
    assert_eq!(resources[0].max_units, 1.0);
    assert_eq!(
        resources[0].meta.units_version,
        Some(RESOURCE_UNITS_PERCENT_VERSION)
    );
    assert_eq!(assignments[0].units, 1.0);
    let exported = export(
        &projects[0],
        &imported.tasks,
        &resources,
        &assignments,
    )
    .expect("legacy snapshot with known resolved provenance exports");
    assert!(exported.contains("<MaxUnits>0.01</MaxUnits>"));
    assert!(exported.contains("<Units>0.01</Units>"));
}

fn baseline_slot(
    slot: u8,
    name: &str,
    imported: &ImportResult,
    actual_hours: f32,
) -> ProjectBaselineSlot {
    let task = &imported.tasks[0];
    let resource = &imported.resources[0];
    let now = chrono::Utc::now();
    ProjectBaselineSlot {
        slot,
        name: name.to_string(),
        revisions: vec![BaselineRevision {
            id: uuid::Uuid::new_v4(),
            revision: 1,
            author: "PM".to_string(),
            reason: "Approved baseline".to_string(),
            approval: BaselineApproval {
                approved: true,
                approved_by: "Owner".to_string(),
                approver_id: None,
                approved_at: now,
                effective_at: now,
            },
            captured_at: now,
            project_start: task.start_date,
            project_finish: Some(task.end_date),
            currency: imported.project.settings.currency.clone(),
            tasks: vec![BaselineTask {
                task_id: task.id,
                name: task.name.clone(),
                wbs: task.wbs.clone(),
                outline_level: task.outline_level,
                start_date: task.start_date,
                end_date: task.end_date,
                duration_days: task.duration_days,
                duration_working_minutes: task.duration_working_minutes,
                work_hours: 4.0,
                actual_hours,
                cost: 0.0,
                percent_complete: 25,
                is_summary: false,
                is_milestone: false,
                time_phased: Vec::new(),
            }],
            assignments: vec![BaselineAssignment {
                assignment_id: uuid::Uuid::new_v4(),
                task_id: task.id,
                resource_id: resource.id,
                resource_name: resource.name.clone(),
                units: 50.0,
                work_hours: 4.0,
                cost: 0.0,
                start_date: task.start_date,
                end_date: task.end_date,
                standard_rate: None,
                overtime_rate: None,
            }],
        }],
    }
}

#[test]
fn known_baseline_slots_round_trip_units_and_actuals_while_unknown_units_refuse() {
    let imported = import_fixture();
    let mut project = imported.project.clone();
    project.baselines = vec![
        baseline_slot(0, "Baseline", &imported, 2.5),
        baseline_slot(1, "Baseline1", &imported, 1.5),
    ];
    let exported = export(
        &project,
        &imported.tasks,
        &imported.resources,
        &imported.assignments,
    )
    .expect("known baseline slots export");
    assert!(exported.contains("<BaselineSlot>"));
    assert_eq!(
        exported.matches("<BaselineAssignment>").count(),
        2,
        "both baseline slots exported"
    );
    assert_eq!(
        exported.matches("<Units>0.5</Units>").count(),
        3,
        "live assignment and both baseline assignments each convert 50% once"
    );
    assert!(exported.contains("<ActualWork>PT2H30M</ActualWork>"));
    assert!(exported.contains("<ActualWork>PT1H30M</ActualWork>"));

    let reopened = import_xml(&exported);
    assert_eq!(reopened.project.baselines.len(), 2);
    for (expected_slot, expected_actual) in [(0_u8, 2.5_f32), (1_u8, 1.5_f32)] {
        let slot = reopened
            .project
            .baselines
            .iter()
            .find(|slot| slot.slot == expected_slot)
            .expect("baseline slot survives cold reopen");
        let revision = slot.latest().expect("baseline revision");
        assert_eq!(revision.tasks[0].actual_hours, expected_actual);
        assert_eq!(revision.assignments.len(), 1);
        assert_eq!(
            revision.assignments[0].units, 50.0,
            "baseline Units ratio converts back to percent exactly once"
        );
        assert_eq!(revision.assignments[0].work_hours, 4.0);
    }

    let mut unknown = project;
    unknown.settings.resource_units_version = 9;
    let error = export(
        &unknown,
        &imported.tasks,
        &imported.resources,
        &imported.assignments,
    )
    .expect_err("unknown project scaling cannot export baseline slots");
    assert_eq!(error.code(), "resource_units_unknown");
    assert_eq!(error.entity(), "project");
    assert_eq!(error.units_error().project_version, 9);
}

fn assert_close_unit(actual: f64, expected: f64, label: &str) {
    assert!(
        (actual - expected).abs() < 1e-6,
        "{label}: expected {expected}, got {actual}"
    );
}
