//! A03 (#4669) — record the Project baseline and cold-reopen evidence offline.
//!
//! The synthetic MSPDI fixture pins task UIDs 7 and 9, resource 5, one
//! assignment, one finish-to-start link and a slot-0 task baseline. It records
//! the native plan identity derived from `GUID`/`UID`, hierarchy, dates, work,
//! baseline revisions and explicit import disclosures. Refusal and MPP
//! capability evidence lives in `project_baseline_refusal_tests.rs`.

use crate::export::{export_ms_project_xml, is_native_mpp_payload};
use crate::import::{ImportFormat, ImportOptions, ImportResult, ProjectImportService};
use crate::project_xml_patch::patch_task_name;
use crate::revision::preview_import;
use crate::types::{BaselineRevision, BaselineTask, DependencyType, ProjectTask, Resource};
use uuid::Uuid;

const PLAN_ID: &str = "ms-project-guid:A03B5EED-0000-4000-8000-000000004669";

const BASELINE_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Project xmlns="http://schemas.microsoft.com/project">
  <GUID>A03B5EED-0000-4000-8000-000000004669</GUID>
  <UID>903</UID>
  <Name>Baseline Probe</Name>
  <StartDate>2026-02-02T09:00:00</StartDate>
  <FinishDate>2026-02-03T17:00:00</FinishDate>
  <ExtendedAttribute><FieldID>0</FieldID><Value>baseline-probe</Value></ExtendedAttribute>
  <Tasks>
    <Task>
      <UID>7</UID><Name>Parent</Name><WBS>1</WBS><OutlineLevel>1</OutlineLevel>
      <Start>2026-02-02T09:00:00</Start><Finish>2026-02-02T17:00:00</Finish>
      <Duration>PT8H0M0S</Duration><Work>PT8H0M0S</Work>
      <Summary>1</Summary><Milestone>0</Milestone>
      <Baseline>
        <Number>0</Number><Start>2026-02-02T09:00:00</Start><Finish>2026-02-02T17:00:00</Finish>
        <Work>PT8H0M0S</Work><Duration>PT8H0M0S</Duration>
      </Baseline>
    </Task>
    <Task>
      <UID>9</UID><ParentUID>7</ParentUID><Name>Child</Name>
      <WBS>1.1</WBS><OutlineLevel>2</OutlineLevel>
      <Start>2026-02-03T09:00:00</Start><Finish>2026-02-03T17:00:00</Finish>
      <Duration>PT8H0M0S</Duration><Work>PT8H0M0S</Work>
      <Summary>0</Summary><Milestone>0</Milestone>
      <PredecessorLink><PredecessorUID>7</PredecessorUID><Type>1</Type><LinkLag>0</LinkLag></PredecessorLink>
      <Baseline>
        <Number>0</Number><Start>2026-02-03T09:00:00</Start><Finish>2026-02-03T17:00:00</Finish>
        <Work>PT8H0M0S</Work><Duration>PT8H0M0S</Duration>
      </Baseline>
    </Task>
  </Tasks>
  <Resources>
    <Resource><UID>5</UID><Name>Resource Five</Name><Type>1</Type><MaxUnits>1</MaxUnits></Resource>
  </Resources>
  <Assignments>
    <Assignment>
      <UID>1</UID><TaskUID>9</TaskUID><ResourceUID>5</ResourceUID>
      <Units>1</Units><Work>PT8H0M0S</Work>
      <Start>2026-02-03T09:00:00</Start><Finish>2026-02-03T17:00:00</Finish>
    </Assignment>
  </Assignments>
</Project>"#;

fn try_xml(xml: &str) -> Result<ImportResult, String> {
    ProjectImportService::new().import(
        xml.as_bytes(),
        ImportOptions {
            format: ImportFormat::MsProjectXml,
            ..ImportOptions::default()
        },
    )
}

fn task_by_uid(result: &ImportResult, uid: i64) -> &ProjectTask {
    match result
        .tasks
        .iter()
        .find(|task| task.meta.source.source_uid == Some(uid))
    {
        Some(task) => task,
        None => {
            assert!(false, "missing task UID {uid}");
            &result.tasks[0]
        }
    }
}

fn resource_by_uid(result: &ImportResult, uid: i64) -> &Resource {
    match result
        .resources
        .iter()
        .find(|resource| resource.meta.source.source_uid == Some(uid))
    {
        Some(resource) => resource,
        None => {
            assert!(false, "missing resource UID {uid}");
            &result.resources[0]
        }
    }
}

fn baseline_task_by_id(revision: &BaselineRevision, task_id: Uuid) -> &BaselineTask {
    match revision
        .tasks
        .iter()
        .find(|task| task.task_id == task_id)
    {
        Some(task) => task,
        None => {
            assert!(false, "baseline missing task id {task_id}");
            &revision.tasks[0]
        }
    }
}

#[test]
fn a03_synthetic_mspdi_baseline_records_identity_hierarchy_work_baseline_and_warnings() {
    let Ok(result) = try_xml(BASELINE_XML) else {
        assert!(false, "synthetic baseline fixture must import");
        return;
    };
    assert_eq!(result.project.name, "Baseline Probe");
    assert_eq!(result.project.start_date.to_string(), "2026-02-02");
    assert_eq!(
        result.project.end_date.map(|date| date.to_string()).as_deref(),
        Some("2026-02-03")
    );
    assert_eq!(result.project.settings.source_plan_id.as_deref(), Some(PLAN_ID));
    assert_eq!(result.project.settings.source_plan_uid, Some(903));
    assert_eq!(result.project.settings.source_kind.as_deref(), Some("ms_project_xml"));
    assert_eq!(result.project.settings.hours_per_day, 8.0);
    assert_eq!(result.stats.tasks_imported, 2);
    assert_eq!(result.stats.tasks_skipped, 0);
    assert_eq!(result.stats.resources_imported, 1);
    assert_eq!(result.stats.assignments_imported, 1);
    assert_eq!(result.stats.dependencies_imported, 1);
    assert_eq!(result.stats.custom_fields_imported, 1);
    let warning_codes: Vec<&str> = result
        .warnings
        .iter()
        .map(|warning| warning.code.as_str())
        .collect();
    assert!(
        warning_codes.contains(&"CALENDAR_HOURS_DEFAULTED"),
        "missing minutes-per-day must be disclosed: {warning_codes:?}"
    );
    assert!(
        warning_codes.contains(&"UNSUPPORTED_XML_PRESERVED"),
        "unknown XML must be preserved and disclosed: {warning_codes:?}"
    );

    let parent = task_by_uid(&result, 7);
    let child = task_by_uid(&result, 9);
    assert_eq!(parent.name, "Parent");
    assert_eq!((parent.wbs.as_str(), parent.outline_level), ("1", 1));
    assert_eq!(parent.meta.source.sibling_order, Some(0));
    assert_eq!(parent.meta.source.source_plan_id.as_deref(), Some(PLAN_ID));
    assert!(parent.is_summary);
    assert_eq!(parent.start_date.to_string(), "2026-02-02");
    assert_eq!(parent.end_date.to_string(), "2026-02-02");
    assert_eq!(parent.duration_working_minutes, Some(480));
    assert_eq!(parent.estimated_hours, Some(8.0));
    assert_eq!(
        parent.meta.start_datetime.map(|value| value.to_string()).as_deref(),
        Some("2026-02-02 09:00:00")
    );
    assert_eq!(
        parent.meta.end_datetime.map(|value| value.to_string()).as_deref(),
        Some("2026-02-02 17:00:00")
    );
    assert_eq!(child.name, "Child");
    assert_eq!(child.parent_id, Some(parent.id));
    assert_eq!((child.wbs.as_str(), child.outline_level), ("1.1", 2));
    assert_eq!(child.meta.source.sibling_order, Some(0));
    assert_eq!(child.meta.source.source_plan_id.as_deref(), Some(PLAN_ID));
    assert!(!child.is_summary);
    assert_eq!(child.start_date.to_string(), "2026-02-03");
    assert_eq!(child.end_date.to_string(), "2026-02-03");
    assert_eq!(child.duration_working_minutes, Some(480));
    assert_eq!(child.estimated_hours, Some(8.0));
    assert_eq!(child.dependencies.len(), 1);
    assert_eq!(child.dependencies[0].predecessor_id, parent.id);
    assert_eq!(child.dependencies[0].dependency_type, DependencyType::FinishToStart);
    assert_eq!(child.dependencies[0].lag_working_ticks, Some(0));

    let resource = resource_by_uid(&result, 5);
    assert_eq!(resource.name, "Resource Five");
    assert_eq!(resource.max_units, 100.0);
    assert_eq!(resource.meta.source.source_plan_id.as_deref(), Some(PLAN_ID));
    assert_eq!(result.assignments.len(), 1);
    let assignment = &result.assignments[0];
    assert_eq!(assignment.meta.source.source_uid, Some(1));
    assert_eq!(assignment.meta.source.source_plan_id.as_deref(), Some(PLAN_ID));
    assert_eq!(assignment.task_id, child.id);
    assert_eq!(assignment.resource_id, resource.id);
    assert_eq!(assignment.units, 100.0);
    assert_eq!(assignment.work_hours, 8.0);
    assert_eq!(assignment.start_date.to_string(), "2026-02-03");
    assert_eq!(assignment.end_date.to_string(), "2026-02-03");

    assert_eq!(result.project.baselines.len(), 1);
    let slot = &result.project.baselines[0];
    assert_eq!((slot.slot, slot.name.as_str()), (0, "Baseline"));
    let Some(revision) = slot.latest() else {
        assert!(false, "slot 0 must have a baseline revision");
        return;
    };
    assert_eq!(revision.revision, 1);
    assert_eq!(revision.author, "Imported");
    assert_eq!(revision.reason, "Imported from Microsoft Project XML");
    assert!(revision.approval.approved);
    assert_eq!(revision.approval.approved_by, "Imported");
    assert_eq!(revision.project_start.to_string(), "2026-02-02");
    assert_eq!(
        revision.project_finish.map(|date| date.to_string()).as_deref(),
        Some("2026-02-03")
    );
    assert_eq!(revision.currency, "USD");
    assert_eq!(revision.tasks.len(), 2);
    assert!(revision.assignments.is_empty());
    let parent_baseline = baseline_task_by_id(revision, parent.id);
    assert_eq!(parent_baseline.name, "Parent");
    assert_eq!((parent_baseline.wbs.as_str(), parent_baseline.outline_level), ("1", 1));
    assert_eq!(parent_baseline.start_date.to_string(), "2026-02-02");
    assert_eq!(parent_baseline.end_date.to_string(), "2026-02-02");
    assert_eq!(parent_baseline.duration_days, 1);
    assert_eq!(parent_baseline.duration_working_minutes, Some(480));
    assert_eq!(parent_baseline.work_hours, 8.0);
    assert_eq!(parent_baseline.actual_hours, 0.0);
    assert!(parent_baseline.is_summary);
    let child_baseline = baseline_task_by_id(revision, child.id);
    assert_eq!(child_baseline.name, "Child");
    assert_eq!((child_baseline.wbs.as_str(), child_baseline.outline_level), ("1.1", 2));
    assert_eq!(child_baseline.start_date.to_string(), "2026-02-03");
    assert_eq!(child_baseline.end_date.to_string(), "2026-02-03");
    assert_eq!(child_baseline.duration_working_minutes, Some(480));
    assert_eq!(child_baseline.work_hours, 8.0);
    assert!(!child_baseline.is_summary);

    let preview = preview_import(None, &[], &[], &[], &result);
    assert_eq!(preview.project_name, "Baseline Probe");
    assert_eq!(preview.source_plan_id.as_deref(), Some(PLAN_ID));
    assert_eq!(preview.source_plan_uid, Some(903));
    assert_eq!((preview.task_count, preview.resource_count), (2, 1));
    assert_eq!(preview.assignment_count, 1);
    assert!(preview
        .warnings
        .iter()
        .any(|warning| warning.code == "CALENDAR_HOURS_DEFAULTED"));
    let parent_row = preview
        .rows
        .iter()
        .find(|row| row.entity == "task" && row.source_uid == Some(7));
    assert!(parent_row.is_some());
    if let Some(row) = parent_row {
        assert_eq!(row.parent_source_uid, None);
        assert_eq!(row.outline_level, Some(1));
        assert_eq!(row.start_date.map(|date| date.to_string()).as_deref(), Some("2026-02-02"));
        assert_eq!(row.finish_date.map(|date| date.to_string()).as_deref(), Some("2026-02-02"));
    }
    let child_row = preview
        .rows
        .iter()
        .find(|row| row.entity == "task" && row.source_uid == Some(9));
    assert!(child_row.is_some());
    if let Some(row) = child_row {
        assert_eq!(row.parent_source_uid, Some(7));
        assert_eq!(row.outline_level, Some(2));
        assert_eq!(row.start_date.map(|date| date.to_string()).as_deref(), Some("2026-02-03"));
        assert_eq!(row.finish_date.map(|date| date.to_string()).as_deref(), Some("2026-02-03"));
    }
}

#[test]
fn a03_exported_baseline_reopens_from_a_fresh_reader_after_a_byte_preserving_rename() {
    let Ok(first) = try_xml(BASELINE_XML) else {
        assert!(false, "synthetic baseline fixture must import");
        return;
    };
    let exported = match export_ms_project_xml(
        &first.project,
        &first.tasks,
        &first.resources,
        &first.assignments,
    ) {
        Ok(xml) => xml,
        Err(error) => {
            assert!(false, "MS Project XML export must succeed: {error}");
            return;
        }
    };
    assert!(exported.contains("<BaselineSlots>"));
    assert!(exported.contains("<BaselineSlot>"));
    assert!(exported.contains("<BaselineTask>"));
    assert!(exported.contains(&format!("<SourcePlanId>{PLAN_ID}</SourcePlanId>")));
    assert!(exported.contains("<SourcePlanUID>903</SourcePlanUID>"));
    assert!(!is_native_mpp_payload(exported.as_bytes()));

    let patched_name = "Child revised & audited";
    let patched = match patch_task_name(
        Some(exported.as_bytes()),
        ImportFormat::MsProjectXml,
        9,
        "Child",
        patched_name,
    ) {
        Ok(outcome) => outcome,
        Err(refusal) => {
            assert!(false, "byte-preserving rename must succeed: {refusal}");
            return;
        }
    };
    assert!(patched.changed);
    let Some(patched_text) = std::str::from_utf8(&patched.bytes).ok() else {
        assert!(false, "patched XML must stay UTF-8");
        return;
    };
    let marker = "<UID>9</UID>\n<ParentUID>7</ParentUID>\n<Name>Child</Name>\n";
    let Some(position) = exported.find(marker) else {
        assert!(false, "exported task UID 9 span must be present");
        return;
    };
    let replacement = "<UID>9</UID>\n<ParentUID>7</ParentUID>\n<Name>Child revised &amp; audited</Name>\n";
    let expected = format!(
        "{}{}{}",
        &exported[..position],
        replacement,
        &exported[position + marker.len()..]
    );
    assert_eq!(patched_text, expected, "only task UID 9's direct Name span may change");

    let Ok(reopened) = try_xml(patched_text) else {
        assert!(false, "patched baseline XML must reopen fresh");
        return;
    };
    assert_eq!(reopened.project.name, "Baseline Probe");
    assert_eq!(reopened.project.start_date.to_string(), "2026-02-02");
    assert_eq!(
        reopened.project.end_date.map(|date| date.to_string()).as_deref(),
        Some("2026-02-03")
    );
    assert_eq!(reopened.project.settings.source_plan_id.as_deref(), Some(PLAN_ID));
    assert_eq!(reopened.project.settings.source_plan_uid, Some(903));
    assert_eq!(reopened.project.settings.preserved_source_xml.len(), 1);
    assert!(reopened
        .warnings
        .iter()
        .any(|warning| warning.code == "UNSUPPORTED_XML_PRESERVED"));

    let new_parent = task_by_uid(&reopened, 7);
    let new_child = task_by_uid(&reopened, 9);
    assert_eq!(new_parent.name, "Parent");
    assert_eq!(new_parent.estimated_hours, Some(8.0));
    assert_eq!(new_child.name, patched_name);
    assert_eq!(new_child.parent_id, Some(new_parent.id));
    assert_eq!(new_child.wbs, "1.1");
    assert_eq!(new_child.estimated_hours, Some(8.0));
    assert_eq!(new_child.dependencies.len(), 1);
    assert_eq!(new_child.dependencies[0].predecessor_id, new_parent.id);
    assert_eq!(new_child.dependencies[0].dependency_type, DependencyType::FinishToStart);
    let new_resource = resource_by_uid(&reopened, 5);
    assert_eq!(new_resource.name, "Resource Five");
    assert_eq!(reopened.assignments.len(), 1);
    assert_eq!(reopened.assignments[0].task_id, new_child.id);
    assert_eq!(reopened.assignments[0].resource_id, new_resource.id);
    assert_eq!(reopened.assignments[0].work_hours, 8.0);
    assert_eq!(reopened.assignments[0].units, 100.0);

    assert_eq!(reopened.project.baselines.len(), 1);
    let slot = &reopened.project.baselines[0];
    assert_eq!((slot.slot, slot.name.as_str()), (0, "Baseline"));
    let Some(revision) = slot.latest() else {
        assert!(false, "reopened baseline slot 0 must have a revision");
        return;
    };
    assert_eq!(revision.project_start.to_string(), "2026-02-02");
    assert_eq!(
        revision.project_finish.map(|date| date.to_string()).as_deref(),
        Some("2026-02-03")
    );
    assert_eq!(revision.tasks.len(), 2);
    let parent_baseline = baseline_task_by_id(revision, new_parent.id);
    assert_eq!(parent_baseline.name, "Parent");
    assert_eq!(parent_baseline.work_hours, 8.0);
    let child_baseline = baseline_task_by_id(revision, new_child.id);
    assert_eq!(child_baseline.name, "Child");
    assert_eq!(child_baseline.work_hours, 8.0);
    assert_eq!(child_baseline.start_date.to_string(), "2026-02-03");
    assert_eq!(child_baseline.end_date.to_string(), "2026-02-03");
}

