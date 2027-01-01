//! #4267 — compiled end-to-end integration tests for the native MPP14 reader.
//!
//! Every fixture under `tests/fixtures/mpp/` is a checked-in OLE Compound
//! File/reference pair, not an in-memory header. The tests exercise the real
//! decoder through typed normalization, compare with the Microsoft Project XML
//! reference by source UID, persist through the service snapshot shape, reload
//! into a fresh service (restart), and verify every unreadable input leaves
//! storage untouched.

use std::collections::BTreeMap;

use botproject::export::export_ms_project_xml;
use botproject::import::{enforce_import_limits, ImportResult};
use botproject::revision::preview_import;
use botproject::{
    ImportFormat, ImportOptions, ProjectImportService, ProjectService, RetainedSourceInput,
};

const MPP14: &[u8] = include_bytes!("fixtures/mpp/mpp14-nested.mpp");
const DESKTOP_MPP14: &[u8] = include_bytes!("fixtures/mpp/mpp14-desktop-delivery.mpp");
const DESKTOP_REFERENCE_XML: &str =
    include_str!("fixtures/mpp/mpp14-desktop-delivery.reference.xml");
const LEGACY_MPP12: &[u8] = include_bytes!("fixtures/mpp/legacy-mpp12.mpp");
const PROTECTED_MPP14: &[u8] = include_bytes!("fixtures/mpp/protected-mpp14.mpp");
const MALFORMED_MPP14: &[u8] = include_bytes!("fixtures/mpp/malformed-mpp14.mpp");
const TRUNCATED_MPP14: &[u8] = include_bytes!("fixtures/mpp/truncated-mpp14.mpp");
const NOT_COMPOUND: &[u8] = include_bytes!("fixtures/mpp/not-compound.mpp");
const RENAMED_XML: &[u8] = include_bytes!("fixtures/mpp/renamed-xml-mpp.mpp");
const REFERENCE_XML: &str = include_str!("fixtures/mpp/mpp14-nested.reference.xml");
const MANIFEST: &str = include_str!("fixtures/mpp/manifest.json");

fn mpp_options() -> ImportOptions {
    ImportOptions {
        format: ImportFormat::MsProjectMpp,
        organization_id: uuid::Uuid::new_v4(),
        owner_id: uuid::Uuid::new_v4(),
        ..ImportOptions::default()
    }
}

fn xml_options() -> ImportOptions {
    ImportOptions {
        format: ImportFormat::MsProjectXml,
        organization_id: uuid::Uuid::new_v4(),
        owner_id: uuid::Uuid::new_v4(),
        ..ImportOptions::default()
    }
}

fn task_uid_by_id(result: &ImportResult) -> BTreeMap<uuid::Uuid, i64> {
    result
        .tasks
        .iter()
        .filter_map(|task| {
            task.meta
                .source
                .source_uid
                .map(|uid| (task.id, uid))
        })
        .collect()
}

fn task_tuples_by_uid(result: &ImportResult) -> BTreeMap<i64, (String, bool, u32, String, String)> {
    result
        .tasks
        .iter()
        .filter_map(|task| {
            task.meta.source.source_uid.map(|uid| {
                (
                    uid,
                    (
                        task.name.clone(),
                        task.is_milestone,
                        task.outline_level,
                        task.start_date.to_string(),
                        task.end_date.to_string(),
                    ),
                )
            })
        })
        .collect()
}

fn dependency_edges_by_uid(result: &ImportResult) -> Vec<(i64, i64, String, Option<i32>)> {
    let uids = task_uid_by_id(result);
    let mut edges = Vec::new();
    for task in &result.tasks {
        let Some(successor) = task.meta.source.source_uid else {
            continue;
        };
        for dependency in &task.dependencies {
            if let Some(predecessor) = uids.get(&dependency.predecessor_id).copied() {
                edges.push((
                    predecessor,
                    successor,
                    format!("{:?}", dependency.dependency_type),
                    dependency.lag_working_ticks,
                ));
            }
        }
    }
    edges.sort();
    edges
}

fn resource_names_by_uid(result: &ImportResult) -> BTreeMap<i64, String> {
    result
        .resources
        .iter()
        .filter_map(|resource| {
            resource
                .meta
                .source
                .source_uid
                .map(|uid| (uid, resource.name.clone()))
        })
        .collect()
}

fn assignment_units_by_uid_pair(result: &ImportResult) -> BTreeMap<(i64, i64), f32> {
    let tasks = task_uid_by_id(result);
    let resources: BTreeMap<uuid::Uuid, i64> = result
        .resources
        .iter()
        .filter_map(|resource| {
            resource
                .meta
                .source
                .source_uid
                .map(|uid| (resource.id, uid))
        })
        .collect();
    let mut assignments = BTreeMap::new();
    for assignment in &result.assignments {
        if let (Some(task_uid), Some(resource_uid)) = (
            tasks.get(&assignment.task_id).copied(),
            resources.get(&assignment.resource_id).copied(),
        ) {
            assignments.insert((task_uid, resource_uid), assignment.units);
        }
    }
    assignments
}

#[tokio::test]
async fn mpp14_fixture_reads_through_decoder_handler_persist_restart_and_reference_xml() {
    let manifest: serde_json::Value =
        serde_json::from_str(MANIFEST).expect("fixture manifest is valid JSON");
    assert_eq!(manifest["generation"], "MPP14");
    assert_eq!(manifest["decoder"]["license"], "Apache-2.0");
    assert!(manifest["authoring_matrix"]
        .as_array()
        .map(|rows| !rows.is_empty() && rows.iter().all(|row| row["generation"] == "MPP14"))
        .unwrap_or(false));
    assert!(MPP14.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]));

    let options = mpp_options();
    let result = ProjectImportService::new()
        .import(MPP14, options.clone())
        .expect("checked-in MPP14 fixture decodes and normalizes");

    assert_eq!(result.project.start_date.to_string(), "2026-01-05");
    assert_eq!(result.project.end_date.map(|d| d.to_string()), Some("2026-01-08".to_string()));
    assert_eq!(result.stats.tasks_imported, 4);
    assert_eq!(result.stats.tasks_skipped, 0);
    assert_eq!(result.stats.dependencies_imported, 3);
    assert_eq!(result.stats.resources_imported, 2);
    assert_eq!(result.stats.assignments_imported, 3);
    assert!(result
        .warnings
        .iter()
        .any(|warning| warning.code == "MPP_UNSUPPORTED_FIELDS"));

    let tasks = task_tuples_by_uid(&result);
    assert_eq!(tasks.len(), 4);
    assert_eq!(tasks[&1].0, "Design");
    assert_eq!(tasks[&2].0, "Build");
    assert_eq!(tasks[&3].0, "Inspect");
    assert_eq!(tasks[&4].0, "Ship");
    assert!(tasks[&4].1, "UID 4 is the zero-duration milestone gate");
    assert_eq!(tasks[&4].2, 3);
    assert_eq!(tasks[&2].2, 2);

    let design = result
        .tasks
        .iter()
        .find(|task| task.meta.source.source_uid == Some(1))
        .expect("Design task exists");
    let build = result
        .tasks
        .iter()
        .find(|task| task.meta.source.source_uid == Some(2))
        .expect("Build task exists");
    let inspect = result
        .tasks
        .iter()
        .find(|task| task.meta.source.source_uid == Some(3))
        .expect("Inspect task exists");
    let ship = result
        .tasks
        .iter()
        .find(|task| task.meta.source.source_uid == Some(4))
        .expect("Ship task exists");
    assert_eq!(build.parent_id, Some(design.id));
    assert_eq!(inspect.parent_id, Some(design.id));
    assert_eq!(ship.parent_id, Some(inspect.id));
    assert!(design.is_summary);
    assert!(inspect.is_summary);
    assert!(ship.is_milestone);
    assert_eq!(build.percent_complete, 50);

    let edges = dependency_edges_by_uid(&result);
    assert_eq!(edges.len(), 3);
    assert!(edges.iter().any(|(pred, succ, kind, ticks)| {
        *pred == 1 && *succ == 2 && kind == "FinishToStart" && *ticks == Some(0)
    }));
    assert!(edges.iter().any(|(pred, succ, kind, ticks)| {
        *pred == 2 && *succ == 3 && kind == "StartToStart" && *ticks == Some(-4_800)
    }));
    assert!(edges.iter().any(|(pred, succ, kind, _)| {
        *pred == 3 && *succ == 4 && kind == "FinishToStart"
    }));

    let resources = resource_names_by_uid(&result);
    assert_eq!(resources.get(&10).map(String::as_str), Some("Alice"));
    assert_eq!(resources.get(&11).map(String::as_str), Some("Bob"));
    let assignments = assignment_units_by_uid_pair(&result);
    assert_eq!(assignments.get(&(2, 10)).copied(), Some(50.0));
    assert_eq!(assignments.get(&(3, 10)).copied(), Some(100.0));
    assert_eq!(assignments.get(&(2, 11)).copied(), Some(50.0));

    // Preview before commit: dates, hierarchy, milestones, links, resources,
    // assignments and unsupported fields are all present for a new import.
    let preview = preview_import(None, &[], &[], &[], &result);
    assert_eq!(preview.project_name, result.project.name);
    assert_eq!(
        preview.project_start_date.map(|date| date.to_string()),
        Some("2026-01-05".to_string())
    );
    assert_eq!(
        preview.project_finish_date.map(|date| date.to_string()),
        Some("2026-01-08".to_string())
    );
    assert_eq!(preview.task_count, 4);
    assert_eq!(preview.resource_count, 2);
    assert_eq!(preview.assignment_count, 3);
    assert!(preview
        .warnings
        .iter()
        .any(|warning| warning.code == "MPP_UNSUPPORTED_FIELDS"));
    assert!(preview.rows.iter().any(|row| {
        row.entity == "task"
            && row.source_uid == Some(4)
            && row.is_milestone
            && row.parent_source_uid == Some(3)
            && row.outline_level == Some(3)
            && row.start_date.is_some()
            && row.finish_date.is_some()
            && row.milestone_effect.is_some()
    }));
    assert!(preview.rows.iter().any(|row| {
        row.entity == "task"
            && row.source_uid == Some(3)
            && row
                .dependency_effects
                .iter()
                .any(|effect| effect.contains("dependency_added:predecessor=Some(2)"))
    }));
    assert!(preview.rows.iter().any(|row| row.entity == "resource" && row.source_uid == Some(10)));
    assert!(preview.rows.iter().any(|row| row.entity == "assignment"));

    // Persist through the real snapshot shape, serialize as a restart row and
    // hydrate a fresh service instance.
    let service = ProjectService::new();
    let org = result.project.organization_id;
    let stored = service
        .import_data_durable(result.clone())
        .await
        .expect("durable import stores the fixture");
    assert_eq!(stored.project.revision, 1);
    let snapshot = service
        .export_snapshot_json(org)
        .await
        .expect("snapshot exports");
    let row_json = serde_json::to_string(&snapshot).expect("snapshot serializes");
    drop(service);

    let restarted = ProjectService::new();
    let reloaded: serde_json::Value =
        serde_json::from_str(&row_json).expect("snapshot row parses after restart");
    restarted
        .load_snapshot_json(reloaded)
        .await
        .expect("snapshot reloads");
    let restarted_project = restarted
        .get_project(result.project.id)
        .await
        .expect("project survives restart");
    assert_eq!(restarted_project.name, result.project.name);
    let restarted_tasks = restarted
        .get_tasks_for_project(result.project.id)
        .await;
    let restarted_resources = restarted
        .get_resources_for_project(result.project.id)
        .await;
    let restarted_assignments = restarted
        .get_assignments_for_project(result.project.id)
        .await;
    let mut reloaded_view = result.clone();
    reloaded_view.project = restarted_project;
    reloaded_view.tasks = restarted_tasks;
    reloaded_view.resources = restarted_resources;
    reloaded_view.assignments = restarted_assignments;
    assert_eq!(task_tuples_by_uid(&reloaded_view), tasks);
    assert_eq!(dependency_edges_by_uid(&reloaded_view), edges);
    assert_eq!(resource_names_by_uid(&reloaded_view), resources);
    assert_eq!(assignment_units_by_uid_pair(&reloaded_view), assignments);

    // Compare against the Microsoft Project-authored reference XML by source
    // UID. Internal UUIDs may differ; source UIDs, hierarchy, milestone,
    // links, resources and assignments must agree.
    let reference = ProjectImportService::new()
        .import(REFERENCE_XML.as_bytes(), xml_options())
        .expect("reference XML imports");
    assert_eq!(task_tuples_by_uid(&reference), tasks);
    assert_eq!(dependency_edges_by_uid(&reference), edges);
    assert_eq!(resource_names_by_uid(&reference), resources);
    assert_eq!(assignment_units_by_uid_pair(&reference), assignments);
}

#[test]
fn unreadable_fixtures_are_named_refusals_and_never_create_a_project() {
    let service = ProjectImportService::new();
    let cases: [(&[u8], &str); 5] = [
        (LEGACY_MPP12, "MPP12 (Project 2007)"),
        (PROTECTED_MPP14, "password protected"),
        (MALFORMED_MPP14, "could not be read"),
        (TRUNCATED_MPP14, "truncated"),
        (RENAMED_XML, "not a Microsoft Project"),
    ];
    for (bytes, expected) in cases {
        let error = service
            .import(bytes, mpp_options())
            .expect_err("unreadable input must be refused");
        assert!(
            error.to_lowercase().contains(&expected.to_lowercase()),
            "{expected}: {error}"
        );
        assert!(error.contains("No project was created"), "{error}");
        assert!(error.contains("XML"), "{error}");
    }
    let error = service
        .import(NOT_COMPOUND, mpp_options())
        .expect_err("renamed text is not a compound document");
    assert!(error.contains("not a Microsoft Project"));
    assert!(error.contains("No project was created"));

    // Oversized parsed shape is refused by the typed import limit before any
    // caller can persist it.
    let mut oversized = service
        .import(MPP14, mpp_options())
        .expect("fixture imports");
    let template = oversized.tasks[0].clone();
    oversized.tasks = (0..=botproject::import::MAX_IMPORT_TASKS)
        .map(|_| template.clone())
        .collect();
    let limit_error = enforce_import_limits(&oversized)
        .expect_err("too many parsed tasks must be refused");
    assert_eq!(limit_error.what, "tasks");
    assert!(limit_error.message().contains("refused"));
}


/// A03 (#4669) — synthetic MSPDI with task UIDs 7 and 9, resource 5, one
/// assignment, one finish-to-start link and a task baseline records the
/// native plan identity, hierarchy, dates, work, baseline and disclosures.
#[test]
fn synthetic_mspdi_baseline_records_identity_relationships_and_baseline() {
    let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>Baseline Probe</Name>
  <StartDate>2026-02-02T09:00:00</StartDate>
  <FinishDate>2026-02-03T17:00:00</FinishDate>
  <Tasks>
    <Task>
      <UID>7</UID>
      <ID>1</ID>
      <Name>Parent</Name>
      <WBS>1</WBS>
      <OutlineLevel>1</OutlineLevel>
      <Start>2026-02-02T09:00:00</Start>
      <Finish>2026-02-02T17:00:00</Finish>
      <Duration>PT8H0M0S</Duration>
      <Summary>1</Summary>
      <Milestone>0</Milestone>
      <Baseline>
        <Number>0</Number>
        <Start>2026-02-02T09:00:00</Start>
        <Finish>2026-02-02T17:00:00</Finish>
        <Work>PT8H0M0S</Work>
        <Duration>PT8H0M0S</Duration>
      </Baseline>
    </Task>
    <Task>
      <UID>9</UID>
      <ID>2</ID>
      <Name>Child</Name>
      <WBS>1.1</WBS>
      <OutlineLevel>2</OutlineLevel>
      <Start>2026-02-03T09:00:00</Start>
      <Finish>2026-02-03T17:00:00</Finish>
      <Duration>PT8H0M0S</Duration>
      <Summary>0</Summary>
      <Milestone>0</Milestone>
      <PredecessorLink>
        <PredecessorUID>7</PredecessorUID>
        <Type>1</Type>
        <LinkLag>0</LinkLag>
      </PredecessorLink>
      <Baseline>
        <Number>0</Number>
        <Start>2026-02-03T09:00:00</Start>
        <Finish>2026-02-03T17:00:00</Finish>
        <Work>PT8H0M0S</Work>
        <Duration>PT8H0M0S</Duration>
      </Baseline>
    </Task>
  </Tasks>
  <Resources>
    <Resource>
      <UID>5</UID>
      <ID>1</ID>
      <Name>Resource Five</Name>
      <Type>1</Type>
    </Resource>
  </Resources>
  <Assignments>
    <Assignment>
      <UID>1</UID>
      <TaskUID>9</TaskUID>
      <ResourceUID>5</ResourceUID>
      <Units>1</Units>
      <Work>PT8H0M0S</Work>
      <Start>2026-02-03T09:00:00</Start>
      <Finish>2026-02-03T17:00:00</Finish>
    </Assignment>
  </Assignments>
</Project>"#;

    let result = ProjectImportService::new()
        .import(xml.as_bytes(), xml_options())
        .expect("synthetic MSPDI baseline fixture imports");

    assert_eq!(result.project.name, "Baseline Probe");
    assert_eq!(result.project.start_date.to_string(), "2026-02-02");
    assert_eq!(result.project.end_date.map(|d| d.to_string()), Some("2026-02-03".to_string()));

    let parent = result
        .tasks
        .iter()
        .find(|task| task.meta.source.source_uid == Some(7))
        .expect("task UID 7");
    let child = result
        .tasks
        .iter()
        .find(|task| task.meta.source.source_uid == Some(9))
        .expect("task UID 9");
    assert_eq!(child.parent_id, Some(parent.id));
    assert_eq!(parent.start_date.to_string(), "2026-02-02");
    assert_eq!(child.start_date.to_string(), "2026-02-03");
    assert_eq!(child.duration_working_minutes, Some(480));
    assert_eq!(child.dependencies.len(), 1);
    assert_eq!(child.dependencies[0].predecessor_id, parent.id);
    assert_eq!(
        child.dependencies[0].dependency_type,
        botproject::DependencyType::FinishToStart
    );

    let resource = result
        .resources
        .iter()
        .find(|resource| resource.meta.source.source_uid == Some(5))
        .expect("resource UID 5");
    assert_eq!(resource.name, "Resource Five");
    assert_eq!(result.assignments.len(), 1);
    assert_eq!(result.assignments[0].task_id, child.id);
    assert_eq!(result.assignments[0].resource_id, resource.id);
    assert_eq!(result.assignments[0].work_hours, 8.0);

    let slot = result
        .project
        .baselines
        .iter()
        .find(|slot| slot.slot == 0)
        .expect("baseline slot 0");
    let revision = slot.latest().expect("baseline revision");
    assert_eq!(revision.tasks.len(), 2);
    assert!(revision.tasks.iter().any(|task| task.name == "Parent" && task.work_hours == 8.0));
    assert!(revision.tasks.iter().any(|task| task.name == "Child" && task.work_hours == 8.0));
    assert!(result.warnings.iter().all(|warning| !warning.code.is_empty()));

    let capabilities = botproject::export::mpp::capabilities_json();
    assert_eq!(capabilities["import"]["xml"]["read"], serde_json::json!(true));
    assert_eq!(capabilities["import"]["mpp"]["write"], serde_json::json!(false));
}


/// Independent Microsoft Project 16.0 desktop fixture (#4267).
/// Provenance: EvotecIT/OfficeIMO Project2024 delivery pair at commit
/// 47945f31d530c301f9fbcf4994914d0e995589ff, MIT license (see fixtures/mpp).
#[tokio::test]
async fn microsoft_project_desktop_fixture_matches_reference_xml_and_survives_restart() {
    let independent = botproject::export::read_native_mpp_independently(DESKTOP_MPP14)
        .expect("independent CFB reader accepts the Microsoft Project-authored fixture");
    assert!(independent.native_cfb);
    assert!(independent.has_project_stream);

    let result = ProjectImportService::new()
        .import(DESKTOP_MPP14, mpp_options())
        .expect("Microsoft Project desktop MPP14 fixture imports");

    assert_eq!(result.stats.tasks_imported, 4);
    assert_eq!(result.stats.dependencies_imported, 2);
    assert_eq!(result.stats.resources_imported, 1);
    assert_eq!(result.stats.assignments_imported, 1);

    let tasks = task_tuples_by_uid(&result);
    assert_eq!(tasks.len(), 4);
    assert_eq!(tasks[&2].0, "Design");
    assert_eq!(tasks[&3].0, "Build");
    assert_eq!(tasks[&4].0, "Release");
    assert!(tasks[&4].1, "Release is the Microsoft Project milestone gate");
    let edges = dependency_edges_by_uid(&result);
    assert_eq!(edges.len(), 2);
    assert!(edges.iter().any(|(pred, succ, kind, ticks)| {
        *pred == 2 && *succ == 3 && kind == "FinishToStart" && *ticks == Some(0)
    }));
    assert!(edges.iter().any(|(pred, succ, kind, ticks)| {
        *pred == 3 && *succ == 4 && kind == "FinishToStart" && *ticks == Some(0)
    }));
    let resources = resource_names_by_uid(&result);
    assert_eq!(resources.get(&1).map(String::as_str), Some("Engineer"));
    let assignments = assignment_units_by_uid_pair(&result);
    assert_eq!(assignments.get(&(3, 1)).copied(), Some(100.0));
    assert_eq!(result.assignments[0].work_hours, 40.0);
    let build_notes = result
        .tasks
        .iter()
        .find(|task| task.meta.source.source_uid == Some(3))
        .and_then(|task| task.notes.as_deref())
        .expect("Microsoft Project RTF notes import as plain text");
    assert!(build_notes.contains("Synthetic notes"));
    assert!(!build_notes.contains('\0'), "NUL terminator is stripped for JSONB storage");

    // The independent Microsoft Project XML export must agree by source UID.
    let reference = ProjectImportService::new()
        .import(DESKTOP_REFERENCE_XML.as_bytes(), xml_options())
        .expect("Microsoft Project reference XML imports");
    assert_eq!(task_tuples_by_uid(&reference), tasks);
    assert_eq!(dependency_edges_by_uid(&reference), edges);
    assert_eq!(resource_names_by_uid(&reference), resources);
    assert_eq!(assignment_units_by_uid_pair(&reference), assignments);

    // Persist through the real snapshot shape and reload into a fresh service.
    let service = ProjectService::new();
    let org = result.project.organization_id;
    service
        .import_data_durable(result.clone())
        .await
        .expect("fixture persists");
    let snapshot = service.export_snapshot_json(org).await.expect("snapshot exports");
    let row_json = serde_json::to_string(&snapshot).expect("snapshot serializes");
    drop(service);
    let restarted = ProjectService::new();
    let reloaded: serde_json::Value = serde_json::from_str(&row_json).expect("snapshot parses");
    restarted.load_snapshot_json(reloaded).await.expect("snapshot reloads");
    let restarted_project = restarted.get_project(result.project.id).await.expect("project survives");
    let mut reloaded_view = result.clone();
    reloaded_view.project = restarted_project;
    reloaded_view.tasks = restarted.get_tasks_for_project(result.project.id).await;
    reloaded_view.resources = restarted.get_resources_for_project(result.project.id).await;
    reloaded_view.assignments = restarted.get_assignments_for_project(result.project.id).await;
    assert_eq!(task_tuples_by_uid(&reloaded_view), tasks);
    assert_eq!(dependency_edges_by_uid(&reloaded_view), edges);
    assert_eq!(resource_names_by_uid(&reloaded_view), resources);
    assert_eq!(assignment_units_by_uid_pair(&reloaded_view), assignments);
}

/// #4265/#4266 — the deterministic MPP14 edit chain: native MPP import with
/// retained bytes, durable local edit, regenerated Project XML export, cold
/// XML reopen and revision field diff by source UID. The retained original
/// `.mpp` stays byte-identical and the edit does not leak into it.
#[tokio::test]
async fn mpp_import_local_edit_xml_export_reopen_and_revision_field_diff() {
    let service = ProjectService::new();
    let imported = ProjectImportService::new()
        .import(DESKTOP_MPP14, mpp_options())
        .expect("desktop MPP14 fixture imports");
    let source = RetainedSourceInput {
        source_kind: "ms_project_mpp".to_string(),
        filename: "delivery.mpp".to_string(),
        content_type:
            botproject::retained_source::canonical_content_type("ms_project_mpp").to_string(),
        bytes: DESKTOP_MPP14.to_vec(),
    };
    let stored = service
        .import_data_durable_with_source(imported.clone(), Some(source))
        .await
        .expect("MPP import with retained source persists");
    let project_id = stored.project.id;
    let organization_id = stored.project.organization_id;
    let base_revision = stored.project.revision;

    let mut tasks = service.get_tasks_for_project(project_id).await;
    let mut edited = tasks
        .iter()
        .find(|task| task.meta.source.source_uid == Some(3))
        .cloned()
        .expect("Build task UID 3 exists");
    edited.name = "Build revised".to_string();
    edited.notes = Some("Edited after MPP import & exported".to_string());
    edited.percent_complete = 75;
    edited.status = botproject::TaskStatus::InProgress;
    let saved = service
        .update_task_durable(edited, Some(base_revision))
        .await
        .expect("durable edit succeeds")
        .expect("edited task still exists");
    assert_eq!(saved.name, "Build revised");
    assert_eq!(
        saved.notes.as_deref(),
        Some("Edited after MPP import & exported")
    );

    let project_after = service
        .get_project(project_id)
        .await
        .expect("project exists after edit");
    assert_eq!(project_after.revision, base_revision + 1);
    let tasks_after = service.get_tasks_for_project(project_id).await;
    let resources_after = service.get_resources_for_project(project_id).await;
    let assignments_after = service.get_assignments_for_project(project_id).await;

    // The exact uploaded MPP bytes are still the original retained source.
    let retained = service
        .authorized_retained_source(project_id, organization_id)
        .await
        .expect("original MPP bytes retained across edit");
    assert_eq!(retained.revision, base_revision);
    assert_eq!(
        retained.decode_bytes().expect("retained MPP checksum verifies"),
        DESKTOP_MPP14.to_vec()
    );

    let xml = export_ms_project_xml(
        &project_after,
        &tasks_after,
        &resources_after,
        &assignments_after,
    )
    .expect("regenerated Project XML export");
    assert!(xml.contains("<Name>Build revised</Name>"));
    assert!(
        xml.contains("<Notes>Edited after MPP import &amp; exported</Notes>"),
        "task notes survive regenerated XML export"
    );
    assert!(xml.contains("<PercentComplete>75</PercentComplete>"));
    assert_ne!(xml.as_bytes(), DESKTOP_MPP14);
    assert!(!xml.contains("<FileName>delivery.mpp</FileName>"));

    let reopened = ProjectImportService::new()
        .import(xml.as_bytes(), xml_options())
        .expect("regenerated XML reopens");
    let reopened_build = reopened
        .tasks
        .iter()
        .find(|task| task.meta.source.source_uid == Some(3))
        .expect("reopened Build UID 3");
    assert_eq!(reopened_build.name, "Build revised");
    assert_eq!(
        reopened_build.notes.as_deref(),
        Some("Edited after MPP import & exported")
    );
    assert_eq!(reopened_build.percent_complete, 75);
    assert_eq!(reopened_build.dependencies.len(), 1);
    assert_eq!(
        reopened_build.dependencies[0].dependency_type,
        botproject::DependencyType::FinishToStart
    );
    let reopened_edges = dependency_edges_by_uid(&reopened);
    assert_eq!(reopened_edges.len(), 2);
    assert_eq!(
        resource_names_by_uid(&reopened)
            .get(&1)
            .map(String::as_str),
        Some("Engineer")
    );
    assert_eq!(
        assignment_units_by_uid_pair(&reopened)
            .get(&(3, 1))
            .copied(),
        Some(100.0)
    );

    // Re-importing the original MPP against the edited project reports the
    // local field changes by source UID, never by internal UUID or row order.
    let current_preview = preview_import(
        Some(&project_after),
        &tasks_after,
        &resources_after,
        &assignments_after,
        &imported,
    );
    let original_row = current_preview
        .rows
        .iter()
        .find(|row| row.entity == "task" && row.source_uid == Some(3))
        .expect("revision row for source UID 3");
    assert_eq!(original_row.kind, "changed");
    assert_eq!(original_row.current_id, Some(saved.id));
    assert!(original_row.incoming_id.is_some());
    for field in ["name", "notes", "percent_complete", "status"] {
        assert!(
            original_row
                .changed_fields
                .iter()
                .any(|changed| changed.as_str() == field),
            "original MPP diff must name {field}: {:?}",
            original_row.changed_fields
        );
    }

    // Re-importing the regenerated XML against the same current project does
    // not report the preserved fields as changed again.
    let reopened_preview = preview_import(
        Some(&project_after),
        &tasks_after,
        &resources_after,
        &assignments_after,
        &reopened,
    );
    let reopened_row = reopened_preview
        .rows
        .iter()
        .find(|row| row.entity == "task" && row.source_uid == Some(3))
        .expect("revision row for reopened UID 3");
    assert_eq!(reopened_row.current_id, Some(saved.id));
    for field in ["name", "notes", "percent_complete"] {
        assert!(
            !reopened_row
                .changed_fields
                .iter()
                .any(|changed| changed.as_str() == field),
            "XML reopen must not report {field} as changed again: {:?}",
            reopened_row.changed_fields
        );
    }

    // The 10,000-task boundary is admitted; one more task is refused before
    // the service can store a partial schedule.
    let template = imported.tasks[0].clone();
    let mut at_limit = imported.clone();
    at_limit.tasks = (0..botproject::import::MAX_IMPORT_TASKS)
        .map(|_| template.clone())
        .collect();
    enforce_import_limits(&at_limit).expect("exactly 10,000 parsed tasks are admitted");
    let mut over_limit = imported.clone();
    over_limit.tasks = (0..=botproject::import::MAX_IMPORT_TASKS)
        .map(|_| template.clone())
        .collect();
    let limit_error = enforce_import_limits(&over_limit)
        .expect_err("10,001 parsed tasks are refused");
    assert_eq!(limit_error.what, "tasks");
    assert_eq!(limit_error.limit, 10_000);
    assert_eq!(limit_error.code(), "project_import_tasks_limit");
    assert!(limit_error.message().contains("10001"));
}
