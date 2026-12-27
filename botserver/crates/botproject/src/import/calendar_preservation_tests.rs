//! P02/P04 — preserved unknown XML, calendar disclosure, raw duration and
//! exact split-shift / elapsed working-time fixtures.
use super::*;

use crate::export::export_ms_project_xml;
use chrono::{NaiveDate, NaiveDateTime};

fn import(xml: &str) -> ImportResult {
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

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).expect("fixture date")
}

fn instant(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> NaiveDateTime {
    date(year, month, day)
        .and_hms_opt(hour, minute, 0)
        .expect("fixture time")
}

fn split_shift_settings(monday_holiday: bool) -> ProjectSettings {
    let mut settings = ProjectSettings::default();
    settings.working_days = vec![
        Weekday::Monday,
        Weekday::Tuesday,
        Weekday::Wednesday,
        Weekday::Thursday,
        Weekday::Friday,
    ];
    settings.hours_per_day = 8.0;
    let mut windows = Vec::new();
    for weekday in &settings.working_days {
        windows.push(WorkingWindow {
            weekday: *weekday,
            start_minute: 9 * 60,
            end_minute: 12 * 60,
        });
        windows.push(WorkingWindow {
            weekday: *weekday,
            start_minute: 13 * 60,
            end_minute: 18 * 60,
        });
    }
    settings.working_windows = windows;
    if monday_holiday {
        let holiday = date(2026, 9, 7);
        settings.holidays = vec![holiday];
        settings.calendar_exceptions = vec![CalendarException {
            date: holiday,
            working: false,
            windows: Vec::new(),
            name: Some("Monday holiday".to_string()),
        }];
    }
    settings
}

const SPLIT_SHIFT_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>Split shift</Name>
  <StartDate>2026-09-04T16:00:00</StartDate>
  <MinutesPerDay>480</MinutesPerDay>
  <CalendarUID>1</CalendarUID>
  <Calendars>
    <Calendar>
      <UID>1</UID>
      <Name>Split 09-12 13-18</Name>
      <IsBaseCalendar>1</IsBaseCalendar>
      <WeekDays>
        <WeekDay><DayType>2</DayType><DayWorking>1</DayWorking><WorkingTimes><WorkingTime><FromTime>09:00:00</FromTime><ToTime>12:00:00</ToTime></WorkingTime><WorkingTime><FromTime>13:00:00</FromTime><ToTime>18:00:00</ToTime></WorkingTime></WorkingTimes></WeekDay>
        <WeekDay><DayType>3</DayType><DayWorking>1</DayWorking><WorkingTimes><WorkingTime><FromTime>09:00:00</FromTime><ToTime>12:00:00</ToTime></WorkingTime><WorkingTime><FromTime>13:00:00</FromTime><ToTime>18:00:00</ToTime></WorkingTime></WorkingTimes></WeekDay>
        <WeekDay><DayType>4</DayType><DayWorking>1</DayWorking><WorkingTimes><WorkingTime><FromTime>09:00:00</FromTime><ToTime>12:00:00</ToTime></WorkingTime><WorkingTime><FromTime>13:00:00</FromTime><ToTime>18:00:00</ToTime></WorkingTime></WorkingTimes></WeekDay>
        <WeekDay><DayType>5</DayType><DayWorking>1</DayWorking><WorkingTimes><WorkingTime><FromTime>09:00:00</FromTime><ToTime>12:00:00</ToTime></WorkingTime><WorkingTime><FromTime>13:00:00</FromTime><ToTime>18:00:00</ToTime></WorkingTime></WorkingTimes></WeekDay>
        <WeekDay><DayType>6</DayType><DayWorking>1</DayWorking><WorkingTimes><WorkingTime><FromTime>09:00:00</FromTime><ToTime>12:00:00</ToTime></WorkingTime><WorkingTime><FromTime>13:00:00</FromTime><ToTime>18:00:00</ToTime></WorkingTime></WorkingTimes></WeekDay>
      </WeekDays>
    </Calendar>
  </Calendars>
  <Tasks>
    <Task>
      <UID>7</UID>
      <Name>Survey</Name>
      <WBS>1</WBS>
      <OutlineLevel>1</OutlineLevel>
      <Start>2026-09-04T16:00:00</Start>
      <Duration>PT4H</Duration>
    </Task>
  </Tasks>
</Project>"#;

#[test]
fn four_hours_from_friday_1600_ends_monday_1100_and_holiday_moves_to_tuesday() {
    let settings = split_shift_settings(false);
    let start = instant(2026, 9, 4, 16, 0);
    let finish = crate::work_time::add_working_minutes(&settings, start, 240, false);
    assert_eq!(finish, instant(2026, 9, 7, 11, 0));

    let holiday_settings = split_shift_settings(true);
    let holiday_finish = crate::work_time::add_working_minutes(&holiday_settings, start, 240, false);
    assert_eq!(holiday_finish, instant(2026, 9, 8, 11, 0));

    let imported = import(SPLIT_SHIFT_XML);
    let task = &imported.tasks[0];
    assert_eq!(task.meta.start_datetime, Some(start));
    assert_eq!(task.meta.end_datetime, Some(instant(2026, 9, 7, 11, 0)));
    assert_eq!(task.duration_working_minutes, Some(240));
    assert_eq!(
        imported.project.settings.working_windows.len(),
        10,
        "split windows survive import"
    );

    let holiday_xml = SPLIT_SHIFT_XML.replace(
        "    </Calendar>",
        "      <Exceptions><Exception><Name>Monday holiday</Name><TimePeriod><FromDate>2026-09-07T00:00:00</FromDate><ToDate>2026-09-07T23:59:00</ToDate></TimePeriod><DayWorking>0</DayWorking></Exception></Exceptions>\n    </Calendar>",
    );
    let holiday_import = import(&holiday_xml);
    assert_eq!(
        holiday_import.tasks[0].meta.end_datetime,
        Some(instant(2026, 9, 8, 11, 0))
    );
}

#[test]
fn elapsed_duration_uses_civil_elapsed_time_not_working_windows() {
    let settings = split_shift_settings(true);
    let start = instant(2026, 9, 4, 16, 0);
    let finish = crate::work_time::add_working_minutes(&settings, start, 240, true);
    assert_eq!(finish, instant(2026, 9, 4, 20, 0));
}

#[test]
fn missing_calendar_hours_is_disclosed_and_never_silently_assumed() {
    let minimal = r#"<?xml version="1.0"?>
<Project>
  <Name>Minimal</Name>
  <Tasks>
    <Task><UID>1</UID><Name>Task</Name><WBS>1</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-01T00:00:00</Start><Duration>PT8H</Duration></Task>
  </Tasks>
</Project>"#;
    let imported = import(minimal);
    assert_eq!(imported.project.settings.hours_per_day, 8.0);
    assert!(imported
        .warnings
        .iter()
        .any(|warning| warning.code == "CALENDAR_HOURS_DEFAULTED"));

    let declared = minimal.replace(
        "<Name>Minimal</Name>",
        "<Name>Declared</Name><MinutesPerDay>360</MinutesPerDay>",
    );
    let declared_import = import(&declared);
    assert_eq!(declared_import.project.settings.hours_per_day, 6.0);
    assert!(!declared_import
        .warnings
        .iter()
        .any(|warning| warning.code == "CALENDAR_HOURS_DEFAULTED"));
}

#[test]
fn unsupported_duration_text_is_kept_raw_and_re_exported() {
    let xml = r#"<?xml version="1.0"?>
<Project>
  <Name>Raw duration</Name>
  <MinutesPerDay>480</MinutesPerDay>
  <Tasks>
    <Task><UID>1</UID><Name>Odd duration</Name><WBS>1</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-01T00:00:00</Start><Finish>2026-09-01T00:00:00</Finish><Duration>5</Duration></Task>
  </Tasks>
</Project>"#;
    let imported = import(xml);
    let task = &imported.tasks[0];
    assert_eq!(task.meta.raw_source_duration.as_deref(), Some("5"));
    assert!(imported
        .warnings
        .iter()
        .any(|warning| warning.code == "DURATION_UNIT_NOT_PARSED"));
    let exported = export_ms_project_xml(
        &imported.project,
        &imported.tasks,
        &imported.resources,
        &imported.assignments,
    )
    .expect("MS Project XML export");
    assert!(exported.contains("<Duration>5</Duration>"));
}

#[test]
fn unknown_custom_timephased_and_vendor_xml_is_preserved_and_exported() {
    let xml = r#"<?xml version="1.0"?>
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>Preserved XML</Name>
  <MinutesPerDay>480</MinutesPerDay>
  <Tasks>
    <Task>
      <UID>1</UID>
      <Name>Task</Name>
      <WBS>1</WBS>
      <OutlineLevel>1</OutlineLevel>
      <Start>2026-09-01T00:00:00</Start>
      <Finish>2026-09-01T00:00:00</Finish>
      <Duration>PT8H</Duration>
      <ExtendedAttribute><FieldID>188743731</FieldID><Value>Custom</Value></ExtendedAttribute>
      <TimephasedData><Type>1</Type><UID>1</UID><Start>2026-09-01T00:00:00</Start><Finish>2026-09-01T08:00:00</Finish><Value>PT8H0M0S</Value></TimephasedData>
      <VendorExtension><VendorTag>abc</VendorTag></VendorExtension>
    </Task>
  </Tasks>
</Project>"#;
    let imported = import(xml);
    assert!(imported
        .warnings
        .iter()
        .any(|warning| warning.code == "UNSUPPORTED_XML_PRESERVED"));
    assert!(imported.stats.custom_fields_imported >= 1);
    let elements = &imported.project.settings.preserved_source_xml;
    assert!(elements
        .iter()
        .any(|element| element.element == "ExtendedAttribute"
            && element.xml.contains("<Value>Custom</Value>")));
    assert!(elements
        .iter()
        .any(|element| element.element == "TimephasedData"
            && element.xml.contains("<Value>PT8H0M0S</Value>")));
    assert!(elements
        .iter()
        .any(|element| element.element == "VendorExtension"
            && element.xml.contains("<VendorTag>abc</VendorTag>")));

    let exported = export_ms_project_xml(
        &imported.project,
        &imported.tasks,
        &imported.resources,
        &imported.assignments,
    )
    .expect("MS Project XML export");
    assert!(exported.contains("<ExtendedAttribute><FieldID>188743731</FieldID><Value>Custom</Value></ExtendedAttribute>"));
    assert!(exported.contains("<TimephasedData><Type>1</Type>"));
    assert!(exported.contains("<VendorExtension><VendorTag>abc</VendorTag></VendorExtension>"));

    let reopened = import(&exported);
    assert_eq!(
        reopened.project.settings.preserved_source_xml.len(),
        elements.len()
    );
}

#[test]
fn day_based_work_uses_declared_calendar_hours_instead_of_eight() {
    let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>Six hour work</Name>
  <StartDate>2026-09-07T09:00:00</StartDate>
  <MinutesPerDay>360</MinutesPerDay>
  <CalendarUID>1</CalendarUID>
  <Calendars>
    <Calendar>
      <UID>1</UID><Name>Six hour split</Name><IsBaseCalendar>1</IsBaseCalendar>
      <WeekDays>
        <WeekDay><DayType>2</DayType><DayWorking>1</DayWorking><WorkingTimes><WorkingTime><FromTime>09:00:00</FromTime><ToTime>12:00:00</ToTime></WorkingTime><WorkingTime><FromTime>13:00:00</FromTime><ToTime>16:00:00</ToTime></WorkingTime></WorkingTimes></WeekDay>
      </WeekDays>
    </Calendar>
  </Calendars>
  <Tasks>
    <Task>
      <UID>1</UID><Name>Work in days</Name><WBS>1</WBS><OutlineLevel>1</OutlineLevel>
      <Start>2026-09-07T09:00:00</Start><Duration>P1D</Duration>
      <Work>P1D</Work><ActualWork>P1D</ActualWork><RemainingWork>P1D</RemainingWork>
    </Task>
  </Tasks>
  <Resources>
    <Resource><UID>7</UID><Name>Crew</Name><Type>1</Type><MaxUnits>1</MaxUnits></Resource>
  </Resources>
  <Assignments>
    <Assignment><UID>3</UID><TaskUID>1</TaskUID><ResourceUID>7</ResourceUID><Units>1</Units><Work>P1D</Work></Assignment>
  </Assignments>
</Project>"#;
    let imported = import(xml);
    assert_eq!(imported.project.settings.hours_per_day, 6.0);
    let task = &imported.tasks[0];
    assert_eq!(task.duration_working_minutes, Some(360));
    assert_eq!(task.estimated_hours, Some(6.0));
    assert_eq!(task.actual_hours, Some(6.0));
    assert_eq!(task.remaining_work_hours, Some(6.0));
    assert_eq!(imported.assignments[0].work_hours, 6.0);
    assert_eq!(imported.assignments[0].meta.work_present, Some(true));

    let exported = export_ms_project_xml(
        &imported.project,
        &imported.tasks,
        &imported.resources,
        &imported.assignments,
    )
    .expect("six hour work export");
    assert!(exported.contains("<ActualWork>PT6H</ActualWork>"));
    assert!(exported.contains("<RemainingWork>PT6H</RemainingWork>"));
    assert!(exported.contains("<Work>PT6H</Work>"));
    assert!(!exported.contains("<Work>PT8H</Work>"));
}

#[test]
fn missing_calendar_reference_warns_discloses_in_preview_and_uses_declared_hours() {
    let xml = r#"<?xml version="1.0"?>
<Project>
  <Name>Missing calendar</Name>
  <StartDate>2026-09-07T09:00:00</StartDate>
  <MinutesPerDay>360</MinutesPerDay>
  <CalendarUID>99</CalendarUID>
  <Tasks>
    <Task>
      <UID>7</UID>
      <Name>Survey</Name>
      <WBS>1</WBS>
      <OutlineLevel>1</OutlineLevel>
      <CalendarUID>99</CalendarUID>
      <Start>2026-09-07T09:00:00</Start>
      <Duration>PT6H</Duration>
    </Task>
  </Tasks>
</Project>"#;
    let imported = import(xml);
    let missing: Vec<_> = imported
        .warnings
        .iter()
        .filter(|warning| warning.code == "CALENDAR_NOT_FOUND")
        .collect();
    assert_eq!(missing.len(), 1, "missing calendar is named once");
    assert!(missing[0].message.contains("CalendarUID"));
    assert!(missing[0].message.contains("Confirm working days and hours"));
    assert!(!imported
        .warnings
        .iter()
        .any(|warning| warning.code == "CALENDAR_HOURS_DEFAULTED"));
    assert_eq!(
        imported.project.settings.hours_per_day, 6.0,
        "declared 6h day is kept instead of guessing 8h"
    );
    assert_ne!(imported.project.settings.hours_per_day, 8.0);
    let task = &imported.tasks[0];
    assert_eq!(task.meta.calendar_uid, Some(99));
    assert_eq!(task.duration_working_minutes, Some(360));

    let preview = crate::revision::preview_import(None, &[], &[], &[], &imported);
    assert!(preview
        .warnings
        .iter()
        .any(|warning| warning.code == "CALENDAR_NOT_FOUND"));
    let disclosed = preview
        .unresolved_references
        .iter()
        .find(|issue| issue.code == "CALENDAR_NOT_FOUND")
        .expect("preview discloses the missing calendar reference");
    assert!(disclosed.message.contains("CalendarUID"));
    assert!(disclosed.message.contains("Confirm working days and hours"));
}
