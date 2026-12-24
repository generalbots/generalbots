//! P05/P07 — approval binding covers timezone warnings, preserved unknown XML
//! and the complete task metadata, not only names or row positions.
use super::revision_4275_fixture_tests::import_xml;
use super::{preview_approval_token, preview_import};

const LOCAL_XML: &str = r#"<?xml version="1.0"?>
<Project>
  <Name>Timezone Plan</Name>
  <SourcePlanId>plan-timezone</SourcePlanId>
  <StartDate>2026-09-07T09:00:00</StartDate>
  <FinishDate>2026-09-09T17:00:00</FinishDate>
  <MinutesPerDay>480</MinutesPerDay>
  <Tasks>
    <Task><UID>1</UID><Name>A</Name><WBS>1</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-07T09:00:00</Start><Finish>2026-09-07T17:00:00</Finish><Duration>PT8H</Duration></Task>
    <Task><UID>2</UID><Name>B</Name><WBS>2</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-08T09:00:00</Start><Finish>2026-09-08T17:00:00</Finish><Duration>PT8H</Duration><PredecessorLink><PredecessorUID>1</PredecessorUID><Type>1</Type><LinkLag>0</LinkLag></PredecessorLink></Task>
    <Task><UID>3</UID><Name>C</Name><WBS>3</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-09T09:00:00</Start><Finish>2026-09-09T17:00:00</Finish><Duration>PT8H</Duration><PredecessorLink><PredecessorUID>2</PredecessorUID><Type>1</Type><LinkLag>0</LinkLag></PredecessorLink></Task>
  </Tasks>
</Project>"#;

fn preview_tokens(current_xml: &str, incoming_xml: &str) -> (String, crate::revision::ImportPreview) {
    let current = import_xml(current_xml);
    let incoming = import_xml(incoming_xml);
    let preview = preview_import(
        Some(&current.project),
        &current.tasks,
        &current.resources,
        &current.assignments,
        &incoming,
    );
    (preview.approval_token.clone(), preview)
}

#[test]
fn approval_binds_timezone_warnings_and_full_source_metadata() {
    let (base_token, base_preview) = preview_tokens(LOCAL_XML, LOCAL_XML);
    assert!(!base_preview
        .warnings
        .iter()
        .any(|warning| warning.code == "TIMEZONE_OFFSET_DROPPED"));

    // The civil timestamps are identical, but the source carries timezone
    // offsets and a timezone disclosure. The preview must not reuse the old
    // approval for the different source bytes.
    let zoned = LOCAL_XML
        .replace("T09:00:00", "T09:00:00Z")
        .replace("T17:00:00", "T17:00:00Z");
    let (zoned_token, zoned_preview) = preview_tokens(LOCAL_XML, &zoned);
    assert_ne!(base_token, zoned_token);
    assert!(zoned_preview
        .warnings
        .iter()
        .any(|warning| warning.code == "TIMEZONE_OFFSET_DROPPED"));
    assert_eq!(zoned_preview.schedule_precision, "minute");
    assert_eq!(zoned_preview.base_revision, Some(0));

    // Unknown source XML is preserved and changes the source identity even
    // when no schedule row changes.
    let unknown = LOCAL_XML.replace(
        "  <Tasks>",
        "  <ExtendedAttribute><FieldID>1</FieldID><Value>alpha</Value></ExtendedAttribute>\n  <Tasks>",
    );
    let (unknown_token, unknown_preview) = preview_tokens(LOCAL_XML, &unknown);
    assert_ne!(base_token, unknown_token);
    assert!(unknown_preview
        .warnings
        .iter()
        .any(|warning| warning.code == "UNSUPPORTED_XML_PRESERVED"));
}

#[test]
fn timezone_preview_keeps_affected_successor_set_and_rows_bind_approval() {
    let renamed_zoned = LOCAL_XML
        .replace("T09:00:00", "T09:00:00Z")
        .replace("T17:00:00", "T17:00:00Z")
        .replace("<Name>B</Name>", "<Name>B renamed</Name>");
    let current = import_xml(LOCAL_XML);
    let incoming = import_xml(&renamed_zoned);
    let preview = preview_import(
        Some(&current.project),
        &current.tasks,
        &current.resources,
        &current.assignments,
        &incoming,
    );
    assert!(preview
        .warnings
        .iter()
        .any(|warning| warning.code == "TIMEZONE_OFFSET_DROPPED"));
    assert_eq!(preview.schedule_precision, "minute");
    assert!(preview
        .affected_tasks
        .iter()
        .any(|task| task.source_uid == Some(2) && task.kind == "changed"));
    assert!(preview
        .affected_tasks
        .iter()
        .any(|task| task.source_uid == Some(3)
            && task.kind == "dependency_impact"
            && task.reason.contains("dependency_successor_of:2")));

    let direct = preview_approval_token(
        Some(&current.project),
        &incoming,
        &preview.rows,
        &preview.pending_decisions,
        &preview.blocking_issues,
    );
    assert_eq!(direct, preview.approval_token);
    let mut fewer_rows = preview.rows.clone();
    fewer_rows.pop();
    assert_ne!(
        direct,
        preview_approval_token(
            Some(&current.project),
            &incoming,
            &fewer_rows,
            &preview.pending_decisions,
            &preview.blocking_issues,
        )
    );
}
