//! A04 (#4667) — assertions over the standalone Project XML oracle.

use crate::export::export_ms_project_xml;

use super::project_xml_oracle::{
    assert_only_allowed_change, compare_project_xml, parse_tree, tag_count,
};
use super::*;

const PROJECT_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>Rust Office Oracle</Name>
  <StartDate>2026-09-01T09:00:00</StartDate>
  <FinishDate>2026-09-04T17:00:00</FinishDate>
  <MinutesPerDay>480</MinutesPerDay>
  <Tasks>
    <Task>
      <UID>1</UID><Name>Design</Name><WBS>1</WBS><OutlineLevel>1</OutlineLevel>
      <Start>2026-09-01T09:00:00</Start><Finish>2026-09-02T17:00:00</Finish>
      <Duration>PT16H</Duration>
    </Task>
    <Task>
      <UID>2</UID><Name>Build</Name><WBS>2</WBS><OutlineLevel>1</OutlineLevel>
      <Start>2026-09-03T09:00:00</Start><Finish>2026-09-04T17:00:00</Finish>
      <Duration>PT16H</Duration>
      <PredecessorLink><PredecessorUID>1</PredecessorUID><Type>1</Type><LinkLag>0</LinkLag></PredecessorLink>
    </Task>
  </Tasks>
  <Resources>
    <Resource><UID>10</UID><Name>Ana</Name><Type>1</Type></Resource>
    <Resource><UID>11</UID><Name>Beto</Name><Type>1</Type></Resource>
  </Resources>
  <Assignments>
    <Assignment>
      <UID>1</UID><TaskUID>1</TaskUID><ResourceUID>10</ResourceUID>
      <Units>1</Units><Work>PT16H</Work>
      <Start>2026-09-01T09:00:00</Start><Finish>2026-09-02T17:00:00</Finish>
    </Assignment>
    <Assignment>
      <UID>2</UID><TaskUID>2</TaskUID><ResourceUID>11</ResourceUID>
      <Units>1</Units><Work>PT16H</Work>
      <Start>2026-09-03T09:00:00</Start><Finish>2026-09-04T17:00:00</Finish>
    </Assignment>
  </Assignments>
</Project>"#;

#[test]
fn project_control_pair_identical_and_exact_allowed_edit_pass() {
    let identical = compare_project_xml(PROJECT_XML, PROJECT_XML).expect("identical project XML");
    assert!(identical.is_empty(), "identical pairs must have no deltas: {identical:?}");

    let edited = PROJECT_XML.replacen("<Name>Design</Name>", "<Name>Design v2</Name>", 1);
    assert_ne!(edited, PROJECT_XML);
    assert_only_allowed_change(PROJECT_XML, &edited, "task[1].Name", "Design", "Design v2")
        .expect("one exact allowed change must pass");

    let wrong_value = PROJECT_XML.replacen("<Name>Build</Name>", "<Name>Build v2</Name>", 1);
    assert!(
        assert_only_allowed_change(PROJECT_XML, &wrong_value, "task[1].Name", "Design", "Design v2")
            .is_err(),
        "an allowed change at another target must fail"
    );

    let two_edits = edited.replacen("<Name>Build</Name>", "<Name>Build v2</Name>", 1);
    assert!(
        assert_only_allowed_change(PROJECT_XML, &two_edits, "task[1].Name", "Design", "Design v2")
            .is_err(),
        "a second unexpected edit must not be hidden by the allowed delta"
    );
}

#[test]
fn assignment_uid_redirect_fails_with_identical_element_counts() {
    let swapped = PROJECT_XML
        .replacen(
            "<UID>1</UID><TaskUID>1</TaskUID><ResourceUID>10</ResourceUID>",
            "<UID>2</UID><TaskUID>1</TaskUID><ResourceUID>10</ResourceUID>",
            1,
        )
        .replacen(
            "<UID>2</UID><TaskUID>2</TaskUID><ResourceUID>11</ResourceUID>",
            "<UID>1</UID><TaskUID>2</TaskUID><ResourceUID>11</ResourceUID>",
            1,
        );
    assert_ne!(swapped, PROJECT_XML);
    for tag in ["Assignment", "UID", "TaskUID", "ResourceUID"] {
        assert_eq!(
            tag_count(&swapped, tag),
            tag_count(PROJECT_XML, tag),
            "redirect fixture must keep identical <{tag}> counts"
        );
    }
    let deltas = compare_project_xml(PROJECT_XML, &swapped).expect("parse redirected assignments");
    assert!(
        !deltas.is_empty(),
        "swapping assignment UIDs must fail even with identical element counts"
    );
    assert!(
        deltas
            .iter()
            .any(|delta| delta.path.starts_with("assignment[1].")),
        "oracle must name the redirected assignment: {deltas:?}"
    );

    let redirected_task = PROJECT_XML.replacen("<TaskUID>2</TaskUID>", "<TaskUID>1</TaskUID>", 1);
    for tag in ["Assignment", "UID", "TaskUID", "ResourceUID"] {
        assert_eq!(
            tag_count(&redirected_task, tag),
            tag_count(PROJECT_XML, tag),
            "task redirect must keep identical <{tag}> counts"
        );
    }
    let deltas =
        compare_project_xml(PROJECT_XML, &redirected_task).expect("parse redirected task edge");
    assert!(
        deltas
            .iter()
            .any(|delta| delta.path == "assignment[2].TaskUID"
                && delta.before.as_deref() == Some("2")
                && delta.after.as_deref() == Some("1")),
        "task redirect must report the exact assignment edge: {deltas:?}"
    );

    let unknown_resource =
        PROJECT_XML.replacen("<ResourceUID>11</ResourceUID>", "<ResourceUID>99</ResourceUID>", 1);
    let deltas = compare_project_xml(PROJECT_XML, &unknown_resource)
        .expect("parse dangling assignment resource edge");
    assert!(
        deltas.iter().any(|delta| {
            delta.path == "integrity.assignment[2].ResourceUID"
                && delta
                    .after
                    .as_deref()
                    .unwrap_or("")
                    .contains("missing resource UID 99")
        }),
        "dangling assignment resource UID must be caught: {deltas:?}"
    );
}

#[test]
fn project_xml_roundtrip_reopen_second_edit_and_undo() {
    let mut imported = ProjectImportService::new()
        .import(PROJECT_XML.as_bytes(), ImportOptions::default())
        .expect("oracle fixture must import");
    assert_eq!(imported.tasks.len(), 2);
    assert_eq!(imported.resources.len(), 2);
    assert_eq!(imported.assignments.len(), 2);

    let exported = export_ms_project_xml(
        &imported.project,
        &imported.tasks,
        &imported.resources,
        &imported.assignments,
    )
    .expect("MS Project XML export");
    let deltas = compare_project_xml(PROJECT_XML, &exported).expect("parse exported project XML");
    assert!(
        deltas.is_empty(),
        "export must stay semantically equal to the standalone source: {deltas:?}"
    );

    let design = imported
        .tasks
        .iter_mut()
        .find(|task| task.name == "Design")
        .expect("Design task");
    design.name = "Design v2".to_string();
    let edited = export_ms_project_xml(
        &imported.project,
        &imported.tasks,
        &imported.resources,
        &imported.assignments,
    )
    .expect("MS Project XML export");
    assert_only_allowed_change(PROJECT_XML, &edited, "task[1].Name", "Design", "Design v2")
        .expect("first edit must be the only semantic delta");

    let mut reopened = ProjectImportService::new()
        .import(edited.as_bytes(), ImportOptions::default())
        .expect("cold reopen of the edited project");
    assert!(
        reopened.tasks.iter().any(|task| task.name == "Design v2"),
        "fresh parser must see the first edit"
    );
    let build = reopened
        .tasks
        .iter_mut()
        .find(|task| task.name == "Build")
        .expect("Build task");
    build.name = "Build v2".to_string();
    let second = export_ms_project_xml(
        &reopened.project,
        &reopened.tasks,
        &reopened.resources,
        &reopened.assignments,
    )
    .expect("MS Project XML export");
    let deltas = compare_project_xml(PROJECT_XML, &second).expect("parse second edit");
    assert_eq!(deltas.len(), 2, "second edit adds one more delta: {deltas:?}");

    let mut undone = ProjectImportService::new()
        .import(second.as_bytes(), ImportOptions::default())
        .expect("cold reopen after second edit");
    for task in undone.tasks.iter_mut() {
        if task.name == "Design v2" {
            task.name = "Design".to_string();
        } else if task.name == "Build v2" {
            task.name = "Build".to_string();
        }
    }
    let restored = export_ms_project_xml(
        &undone.project,
        &undone.tasks,
        &undone.resources,
        &undone.assignments,
    )
    .expect("MS Project XML export");
    let deltas = compare_project_xml(PROJECT_XML, &restored).expect("parse undo export");
    assert!(
        deltas.is_empty(),
        "undo back to the original names must restore the control pair: {deltas:?}"
    );
}

#[test]
fn standalone_xml_oracle_skips_zip_and_rejects_malformed_streams() {
    assert!(parse_tree(PROJECT_XML).is_ok(), "standalone XML needs no ZIP step");
    assert!(
        parse_tree(&PROJECT_XML[..PROJECT_XML.len() / 2]).is_err(),
        "truncated standalone XML must fail as a typed error"
    );
    assert!(
        compare_project_xml(PROJECT_XML, "not xml at all").is_err(),
        "non-XML candidate must be refused"
    );
    assert!(
        ProjectImportService::new()
            .import(b"<Project><Tasks><Task>".as_slice(), ImportOptions::default())
            .is_err(),
        "the production importer must reject malformed project XML without panicking"
    );
}
