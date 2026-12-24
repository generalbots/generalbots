//! P02 — parent-context-aware preservation of unsupported MSPDI fragments.
use super::*;

use crate::export::export_ms_project_xml;
use crate::import::{ImportFormat, ImportOptions, ProjectImportService};
use crate::project_xml_patch::patch_task_name;
use crate::types::{
    PreservedXmlElement, PRESERVED_PARENT_ASSIGNMENT, PRESERVED_PARENT_PROJECT,
    PRESERVED_PARENT_RESOURCE, PRESERVED_PARENT_TASK,
};

const FIXTURE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>Parent Context Fixture</Name>
  <StartDate>2026-09-01T00:00:00</StartDate>
  <MinutesPerDay>480</MinutesPerDay>
  <ExtendedAttribute><FieldID>0</FieldID><Value>project-unknown</Value></ExtendedAttribute>
  <VendorExtension><VendorTag>project-vendor</VendorTag></VendorExtension>
  <Tasks>
    <Task>
      <UID>1</UID>
      <Name>Alpha</Name>
      <WBS>1</WBS>
      <OutlineLevel>1</OutlineLevel>
      <Start>2026-09-01T00:00:00</Start>
      <Finish>2026-09-01T08:00:00</Finish>
      <Duration>PT8H</Duration>
      <ExtendedAttribute><FieldID>188743731</FieldID><UID>99</UID><Value>task-one-attr</Value></ExtendedAttribute>
      <TimephasedData><Type>1</Type><UID>1</UID><Finish>2026-09-01T08:00:00</Finish><Value>PT8H0M0S</Value></TimephasedData>
      <VendorExtension><VendorTag>task-one-vendor</VendorTag></VendorExtension>
    </Task>
    <Task>
      <UID>2</UID>
      <Name>Beta</Name>
      <WBS>2</WBS>
      <OutlineLevel>1</OutlineLevel>
      <Start>2026-09-02T00:00:00</Start>
      <Finish>2026-09-02T08:00:00</Finish>
      <Duration>PT8H</Duration>
      <ExtendedAttribute><FieldID>188743731</FieldID><Value>task-two-attr</Value></ExtendedAttribute>
    </Task>
  </Tasks>
  <Resources>
    <Resource>
      <UID>7</UID>
      <Name>Crew</Name>
      <Type>1</Type>
      <MaxUnits>1</MaxUnits>
      <ExtendedAttribute><FieldID>205520899</FieldID><Value>resource-attr</Value></ExtendedAttribute>
      <CostRateTable><RateTable>0</RateTable><Rates><Rate><StandardRate>10</StandardRate></Rate></Rates></CostRateTable>
      <AvailabilityPeriod><AvailableFrom>2026-01-01T00:00:00</AvailableFrom><AvailableTo>2026-12-31T00:00:00</AvailableTo></AvailabilityPeriod>
    </Resource>
  </Resources>
  <Assignments>
    <Assignment>
      <UID>3</UID>
      <TaskUID>1</TaskUID>
      <ResourceUID>7</ResourceUID>
      <Units>1</Units>
      <TimephasedData><Type>2</Type><UID>3</UID><Value>PT4H0M0S</Value></TimephasedData>
      <VendorExtension><VendorTag>assignment-vendor</VendorTag></VendorExtension>
    </Assignment>
  </Assignments>
</Project>"#;

fn import(xml: &str) -> crate::import::ImportResult {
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

fn fragment<'a>(elements: &'a [PreservedXmlElement], marker: &str) -> &'a PreservedXmlElement {
    elements
        .iter()
        .find(|element| element.xml.contains(marker))
        .unwrap_or_else(|| panic!("missing preserved fragment {marker}"))
}

fn assert_context(
    elements: &[PreservedXmlElement],
    marker: &str,
    expected_kind: &str,
    expected_uid: Option<i64>,
) {
    let element = fragment(elements, marker);
    assert_eq!(
        element.effective_parent_kind(),
        expected_kind,
        "parent kind for {marker}"
    );
    assert_eq!(element.parent_uid, expected_uid, "parent uid for {marker}");
    assert_eq!(
        element.belongs_to_parent(expected_kind, expected_uid),
        true,
        "context predicate for {marker}"
    );
    assert!(
        !element.belongs_to_parent("task", Some(999)),
        "fragment {marker} must not attach to an unrelated parent"
    );
}

fn parent_contexts(elements: &[PreservedXmlElement]) -> Vec<(String, String, String, Option<i64>)> {
    let mut contexts: Vec<(String, String, String, Option<i64>)> = elements
        .iter()
        .map(|element| {
            (
                element.element.clone(),
                element.xml.clone(),
                element.parent_kind.clone(),
                element.parent_uid,
            )
        })
        .collect();
    contexts.sort();
    contexts
}

fn block<'a>(xml: &'a str, tag: &str, uid: i64) -> &'a str {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let uid_marker = format!("<UID>{uid}</UID>");
    let mut cursor = 0_usize;
    while let Some(relative) = xml[cursor..].find(&open) {
        let start = cursor + relative;
        let end_relative = xml[start..].find(&close).expect("balanced block");
        let end = start + end_relative + close.len();
        let candidate = &xml[start..end];
        if candidate.contains(&uid_marker) {
            return candidate;
        }
        cursor = end;
    }
    panic!("missing <{tag}> block with UID {uid}");
}

#[test]
fn unknown_elements_are_bound_to_their_owning_parent_context() {
    let elements = extract_preserved_elements(FIXTURE);
    assert_eq!(elements.len(), 11);
    assert_eq!(fragment(&elements, "project-unknown").element, "ExtendedAttribute");
    assert_eq!(fragment(&elements, "task-one-attr").element, "ExtendedAttribute");
    assert_eq!(fragment(&elements, "task-one-attr").xml.contains("<UID>99</UID>"), true);
    assert_eq!(fragment(&elements, "resource-attr").element, "ExtendedAttribute");
    assert_eq!(fragment(&elements, "assignment-vendor").element, "VendorExtension");

    assert_context(&elements, "project-unknown", PRESERVED_PARENT_PROJECT, None);
    assert_context(&elements, "project-vendor", PRESERVED_PARENT_PROJECT, None);
    assert_context(&elements, "task-one-attr", PRESERVED_PARENT_TASK, Some(1));
    assert_context(&elements, "task-one-vendor", PRESERVED_PARENT_TASK, Some(1));
    assert_context(&elements, "PT8H0M0S", PRESERVED_PARENT_TASK, Some(1));
    assert_context(&elements, "task-two-attr", PRESERVED_PARENT_TASK, Some(2));
    assert_context(&elements, "resource-attr", PRESERVED_PARENT_RESOURCE, Some(7));
    assert_context(&elements, "<CostRateTable>", PRESERVED_PARENT_RESOURCE, Some(7));
    assert_context(&elements, "<AvailabilityPeriod>", PRESERVED_PARENT_RESOURCE, Some(7));
    assert_context(&elements, "PT4H0M0S", PRESERVED_PARENT_ASSIGNMENT, Some(3));
    assert_context(&elements, "assignment-vendor", PRESERVED_PARENT_ASSIGNMENT, Some(3));
}

#[test]
fn export_reemits_unknown_fragments_in_the_same_parent_context() {
    let imported = import(FIXTURE);
    assert_eq!(
        parent_contexts(&imported.project.settings.preserved_source_xml),
        parent_contexts(&extract_preserved_elements(FIXTURE))
    );
    let exported = export_ms_project_xml(
        &imported.project,
        &imported.tasks,
        &imported.resources,
        &imported.assignments,
    )
    .expect("MS Project XML export");

    let task_one = block(&exported, "Task", 1);
    assert!(task_one.contains("task-one-attr"));
    assert!(task_one.contains("task-one-vendor"));
    assert!(task_one.contains("<Value>PT8H0M0S</Value>"));
    assert!(!task_one.contains("task-two-attr"));
    assert!(!task_one.contains("resource-attr"));
    assert!(!task_one.contains("assignment-vendor"));
    assert!(!task_one.contains("project-unknown"));

    let task_two = block(&exported, "Task", 2);
    assert!(task_two.contains("task-two-attr"));
    assert!(!task_two.contains("task-one-attr"));

    let resource = block(&exported, "Resource", 7);
    assert!(resource.contains("resource-attr"));
    assert!(resource.contains("<CostRateTable>"));
    assert!(resource.contains("<AvailabilityPeriod>"));
    assert!(!resource.contains("task-one-attr"));
    assert!(!resource.contains("project-unknown"));

    let assignment = block(&exported, "Assignment", 3);
    assert!(assignment.contains("assignment-vendor"));
    assert!(assignment.contains("<Value>PT4H0M0S</Value>"));
    assert!(!assignment.contains("task-one-attr"));
    assert!(!assignment.contains("resource-attr"));
    assert!(!assignment.contains("project-unknown"));

    for marker in ["project-unknown", "project-vendor"] {
        assert!(exported.contains(marker), "project fragment lost: {marker}");
        for (tag, uid) in [("Task", 1), ("Task", 2), ("Resource", 7), ("Assignment", 3)] {
            assert!(
                !block(&exported, tag, uid).contains(marker),
                "project fragment {marker} flattened into {tag} {uid}"
            );
        }
    }

    let reopened = import(&exported);
    assert_eq!(reopened.project.settings.preserved_source_xml.len(), 11);
    assert_eq!(
        parent_contexts(&reopened.project.settings.preserved_source_xml),
        parent_contexts(&extract_preserved_elements(FIXTURE)),
        "round-trip must preserve every fragment and its parent context"
    );
}

#[test]
fn noop_and_rename_keep_unknown_fragments_with_the_right_parent() {
    let before = parent_contexts(&extract_preserved_elements(FIXTURE));
    let noop = patch_task_name(
        Some(FIXTURE.as_bytes()),
        ImportFormat::MsProjectXml,
        1,
        "Alpha",
        "Alpha",
    )
    .expect("no-op patch");
    assert!(!noop.changed);
    assert_eq!(noop.bytes, FIXTURE.as_bytes());
    assert_eq!(
        parent_contexts(&extract_preserved_elements(
            std::str::from_utf8(&noop.bytes).expect("utf8")
        )),
        before
    );

    let renamed = patch_task_name(
        Some(FIXTURE.as_bytes()),
        ImportFormat::MsProjectXml,
        1,
        "Alpha",
        "Alpha renamed & verified",
    )
    .expect("rename patch");
    assert!(renamed.changed);
    let renamed_text = String::from_utf8(renamed.bytes).expect("utf8");
    assert!(renamed_text.contains("<Name>Alpha renamed &amp; verified</Name>"));
    assert_eq!(
        parent_contexts(&extract_preserved_elements(&renamed_text)),
        before,
        "byte-preserving rename must not move or alter preserved fragments"
    );

    let mut imported = import(FIXTURE);
    let task = imported
        .tasks
        .iter_mut()
        .find(|task| task.meta.source.source_uid == Some(1))
        .expect("task UID 1");
    task.name = "Alpha renamed & verified".to_string();
    let exported = export_ms_project_xml(
        &imported.project,
        &imported.tasks,
        &imported.resources,
        &imported.assignments,
    )
    .expect("MS Project XML export");
    let task_one = block(&exported, "Task", 1);
    assert!(exported.contains("<Name>Alpha renamed &amp; verified</Name>"));
    assert!(task_one.contains("task-one-attr"));
    assert!(task_one.contains("task-one-vendor"));
    assert!(task_one.contains("<Value>PT8H0M0S</Value>"));
    assert!(!task_one.contains("task-two-attr"));
    assert!(!task_one.contains("resource-attr"));
    assert!(block(&exported, "Task", 2).contains("task-two-attr"));
    assert!(block(&exported, "Resource", 7).contains("resource-attr"));
    assert!(block(&exported, "Assignment", 3).contains("assignment-vendor"));
}

#[test]
fn legacy_context_free_elements_remain_project_level() {
    let json = serde_json::json!({
        "element": "VendorExtension",
        "xml": "<VendorExtension><LegacyRoot>legacy-root</LegacyRoot></VendorExtension>"
    });
    let legacy: PreservedXmlElement =
        serde_json::from_value(json).expect("legacy preserved element deserializes");
    assert_eq!(legacy.effective_parent_kind(), PRESERVED_PARENT_PROJECT);
    assert!(legacy.belongs_to_parent(PRESERVED_PARENT_PROJECT, None));

    let mut imported = import(FIXTURE);
    imported.project.settings.preserved_source_xml = vec![legacy];
    let exported = export_ms_project_xml(
        &imported.project,
        &imported.tasks,
        &imported.resources,
        &imported.assignments,
    )
    .expect("MS Project XML export");
    assert!(exported.contains("legacy-root"));
    for (tag, uid) in [("Task", 1), ("Task", 2), ("Resource", 7), ("Assignment", 3)] {
        assert!(
            !block(&exported, tag, uid).contains("legacy-root"),
            "legacy project-level fragment flattened into {tag} {uid}"
        );
    }
    let root_at = exported.find("legacy-root").expect("root fragment");
    let assignments_end = exported.find("</Assignments>").expect("assignments end");
    assert!(root_at > assignments_end);
}
