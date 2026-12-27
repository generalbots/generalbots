//! P03 — byte-preserving single Task/Name patch, positive and refusal cases.
use super::*;

use crate::import::{ImportFormat, ImportOptions, ProjectImportService};

const FIXTURE: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<!-- source comment kept verbatim -->
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>Patch fixture</Name>
  <StartDate>2026-09-07T09:00:00</StartDate>
  <FinishDate>2026-09-09T18:00:00</FinishDate>
  <MinutesPerDay>480</MinutesPerDay>
  <CalendarUID>1</CalendarUID>
  <Calendars>
    <Calendar>
      <UID>1</UID>
      <Name>Standard</Name>
      <IsBaseCalendar>1</IsBaseCalendar>
      <WeekDays>
        <WeekDay><DayType>2</DayType><DayWorking>1</DayWorking><WorkingTimes><WorkingTime><FromTime>09:00:00</FromTime><ToTime>12:00:00</ToTime></WorkingTime><WorkingTime><FromTime>13:00:00</FromTime><ToTime>18:00:00</ToTime></WorkingTime></WorkingTimes></WeekDay>
      </WeekDays>
      <Exceptions>
        <Exception><Name>Site holiday</Name><TimePeriod><FromDate>2026-09-08T00:00:00</FromDate><ToDate>2026-09-08T23:59:00</ToDate></TimePeriod><DayWorking>0</DayWorking></Exception>
      </Exceptions>
    </Calendar>
  </Calendars>
  <Tasks>
    <Task>
      <UID>1</UID>
      <Name>Prepare</Name>
      <WBS>1</WBS>
      <OutlineLevel>1</OutlineLevel>
      <Start>2026-09-07T09:00:00</Start>
      <Finish>2026-09-07T18:00:00</Finish>
      <Duration>PT8H</Duration>
      <ExtendedAttribute><FieldID>188743731</FieldID><Value>Custom</Value></ExtendedAttribute>
    </Task>
    <Task>
      <UID>7</UID>
      <Name>Survey</Name>
      <WBS>2</WBS>
      <OutlineLevel>1</OutlineLevel>
      <Start>2026-09-09T09:00:00</Start>
      <Finish>2026-09-09T18:00:00</Finish>
      <Duration>PT8H</Duration>
      <PredecessorLink><PredecessorUID>1</PredecessorUID><Type>1</Type><LinkLag>0</LinkLag></PredecessorLink>
    </Task>
  </Tasks>
  <Resources>
    <Resource><UID>7</UID><Name>Crew</Name><Type>1</Type><MaxUnits>1</MaxUnits></Resource>
  </Resources>
  <Assignments>
    <Assignment><UID>1</UID><TaskUID>7</TaskUID><ResourceUID>7</ResourceUID><Units>0.5</Units></Assignment>
  </Assignments>
  <BaselineSlots><BaselineSlot><Number>0</Number><Name>Baseline</Name></BaselineSlot></BaselineSlots>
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

fn task<'a>(result: &'a crate::import::ImportResult, uid: i64) -> &'a crate::ProjectTask {
    result
        .tasks
        .iter()
        .find(|task| task.meta.source.source_uid == Some(uid))
        .unwrap_or_else(|| panic!("missing task UID {uid}"))
}

#[test]
fn rename_task_7_escapes_ampersand_once_and_preserves_every_other_byte() {
    let outcome = patch_task_name(
        Some(FIXTURE.as_bytes()),
        ImportFormat::MsProjectXml,
        7,
        "Survey",
        "Survey & estimate",
    )
    .expect("task 7 can be patched");
    assert!(outcome.changed);
    assert_eq!(outcome.escaped_name, "Survey &amp; estimate");
    let patched = String::from_utf8(outcome.bytes.clone()).expect("utf8");
    let expected = FIXTURE.replace(
        "<Name>Survey</Name>",
        "<Name>Survey &amp; estimate</Name>",
    );
    assert_eq!(patched, expected, "only the single Name span changes");
    assert_eq!(patched.matches("Survey &amp; estimate").count(), 1);
    assert!(!patched.contains("&amp;amp;"));

    let before = import(FIXTURE);
    let after = import(&patched);
    assert_eq!(after.tasks.len(), before.tasks.len());
    assert_eq!(task(&after, 7).name, "Survey & estimate");
    assert_eq!(task(&after, 7).meta.source.source_uid, Some(7));
    assert_eq!(task(&after, 1).name, task(&before, 1).name);
    assert_eq!(task(&after, 7).start_date, task(&before, 7).start_date);
    assert_eq!(task(&after, 7).end_date, task(&before, 7).end_date);
    assert_eq!(task(&after, 7).duration_working_minutes, Some(480));
    assert_eq!(
        task(&after, 7).dependencies.len(),
        task(&before, 7).dependencies.len()
    );
    assert_eq!(after.resources.len(), before.resources.len());
    assert_eq!(after.assignments.len(), before.assignments.len());
    assert_eq!(
        after.project.settings.holidays,
        before.project.settings.holidays
    );
    assert_eq!(after.project.settings.calendars.len(), 1);
    assert!(patched.contains("<Exceptions>"));
    assert!(patched.contains("<ExtendedAttribute><FieldID>188743731</FieldID>"));
}

#[test]
fn a_second_save_without_changes_returns_the_original_candidate() {
    let first = patch_task_name(
        Some(FIXTURE.as_bytes()),
        ImportFormat::MsProjectXml,
        7,
        "Survey",
        "Survey & estimate",
    )
    .expect("first patch");
    let second = patch_task_name(
        Some(&first.bytes),
        ImportFormat::MsProjectXml,
        7,
        "Survey & estimate",
        "Survey & estimate",
    )
    .expect("no-op second save");
    assert!(!second.changed);
    assert_eq!(second.bytes, first.bytes);
    assert_eq!(second.escaped_name, "Survey &amp; estimate");
}

#[test]
fn mpp_and_other_sources_never_enter_the_xml_patcher() {
    let refusal = patch_task_name(
        Some(FIXTURE.as_bytes()),
        ImportFormat::MsProjectMpp,
        7,
        "Survey",
        "Survey & estimate",
    )
    .expect_err("MPP must be refused");
    assert_eq!(refusal, PatchRefusal::UnsupportedSourceKind);
    let csv_refusal = patch_task_name(
        Some(b"Name\nSurvey\n"),
        ImportFormat::Csv,
        7,
        "Survey",
        "Survey & estimate",
    )
    .expect_err("CSV must be refused");
    assert_eq!(csv_refusal, PatchRefusal::UnsupportedSourceKind);
}

#[test]
fn missing_source_and_invalid_bytes_are_refused() {
    let missing = patch_task_name(
        None,
        ImportFormat::MsProjectXml,
        7,
        "Survey",
        "Survey & estimate",
    )
    .expect_err("missing source");
    assert_eq!(missing, PatchRefusal::MissingSource);
    let invalid = patch_task_name(
        Some(&[0xff_u8, 0xfe, 0x00]),
        ImportFormat::MsProjectXml,
        7,
        "Survey",
        "Survey & estimate",
    )
    .expect_err("invalid utf8");
    assert_eq!(invalid, PatchRefusal::InvalidUtf8);
}

#[test]
fn ambiguous_names_and_uids_are_refused() {
    let duplicate_uid = FIXTURE.replace(
        "<UID>1</UID>\n      <Name>Prepare</Name>",
        "<UID>7</UID>\n      <Name>Prepare</Name>",
    );
    let ambiguous = patch_task_name(
        Some(duplicate_uid.as_bytes()),
        ImportFormat::MsProjectXml,
        7,
        "Survey",
        "Survey & estimate",
    )
    .expect_err("duplicate UID");
    assert_eq!(ambiguous, PatchRefusal::AmbiguousTaskUid(7));

    let duplicate_name = FIXTURE.replace(
        "<Name>Survey</Name>",
        "<Name>Survey</Name><Name>Survey duplicate</Name>",
    );
    let name_refusal = patch_task_name(
        Some(duplicate_name.as_bytes()),
        ImportFormat::MsProjectXml,
        7,
        "Survey",
        "Survey & estimate",
    )
    .expect_err("two Name nodes");
    assert_eq!(name_refusal, PatchRefusal::AmbiguousNameNode(7));

    let mismatch = patch_task_name(
        Some(FIXTURE.as_bytes()),
        ImportFormat::MsProjectXml,
        7,
        "Survey old",
        "Survey & estimate",
    )
    .expect_err("stale current name");
    match mismatch {
        PatchRefusal::CurrentNameMismatch { expected, found } => {
            assert_eq!(expected, "Survey old");
            assert_eq!(found, "Survey");
        }
        other => panic!("unexpected refusal: {other:?}"),
    }
}

#[test]
fn wrong_root_and_unknown_uid_are_refused_as_malformed_or_missing() {
    let wrong_root = FIXTURE.replacen("<Project ", "<Workbook ", 1);
    let malformed = patch_task_name(
        Some(wrong_root.as_bytes()),
        ImportFormat::MsProjectXml,
        7,
        "Survey",
        "Survey & estimate",
    )
    .expect_err("wrong root");
    assert!(matches!(malformed, PatchRefusal::MalformedXml(_)));
    let missing_uid = patch_task_name(
        Some(FIXTURE.as_bytes()),
        ImportFormat::MsProjectXml,
        99,
        "Survey",
        "Survey & estimate",
    )
    .expect_err("missing uid");
    assert_eq!(missing_uid, PatchRefusal::TaskUidNotFound(99));
}
