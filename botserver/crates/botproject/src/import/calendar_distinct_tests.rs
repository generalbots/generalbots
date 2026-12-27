//! P04 — project, task and resource calendars stay distinct and inherit base rules.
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

fn instant(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(year, month, day)
        .expect("fixture date")
        .and_hms_opt(hour, minute, 0)
        .expect("fixture time")
}

#[test]
fn project_task_and_resource_calendars_stay_distinct_through_export() {
    let imported = import(DISTINCT_CALENDARS_XML);
    assert_eq!(imported.project.settings.source_calendar_uid, Some(1));
    assert_eq!(imported.project.settings.calendars.len(), 3);
    assert!(!imported
        .warnings
        .iter()
        .any(|warning| warning.code == "CALENDAR_NOT_FOUND"));
    assert!(!imported
        .warnings
        .iter()
        .any(|warning| warning.code == "RESOURCE_CALENDAR_IGNORED"));

    let project_task = imported
        .tasks
        .iter()
        .find(|task| task.meta.source.source_uid == Some(1))
        .expect("project calendar task");
    assert_eq!(project_task.meta.calendar_uid, None);
    assert_eq!(
        project_task.meta.end_datetime,
        Some(instant(2026, 9, 7, 11, 0)),
        "project calendar 08-12/13-17 gives Monday 11:00"
    );

    let task_calendar_task = imported
        .tasks
        .iter()
        .find(|task| task.meta.source.source_uid == Some(7))
        .expect("task calendar task");
    assert_eq!(task_calendar_task.meta.calendar_uid, Some(2));
    assert_eq!(
        task_calendar_task.meta.end_datetime,
        Some(instant(2026, 9, 7, 13, 0)),
        "task calendar inherits Friday from base 1 and overrides Monday to 10-14"
    );
    assert_eq!(imported.resources[0].meta.calendar_uid, Some(3));

    let exported = export_ms_project_xml(
        &imported.project,
        &imported.tasks,
        &imported.resources,
        &imported.assignments,
    )
    .expect("distinct calendars export");
    for uid in [1, 2, 3] {
        assert!(
            exported.contains(&format!("<CalendarUID>{uid}</CalendarUID>")),
            "calendar UID {uid} exported"
        );
    }
    let reopened = import(&exported);
    assert_eq!(reopened.project.settings.source_calendar_uid, Some(1));
    assert_eq!(reopened.project.settings.calendars.len(), 3);
    assert_eq!(
        reopened
            .tasks
            .iter()
            .find(|task| task.meta.source.source_uid == Some(1))
            .expect("reopened project task")
            .meta
            .calendar_uid,
        None
    );
    assert_eq!(
        reopened
            .tasks
            .iter()
            .find(|task| task.meta.source.source_uid == Some(7))
            .expect("reopened task calendar task")
            .meta
            .calendar_uid,
        Some(2)
    );
    assert_eq!(reopened.resources[0].meta.calendar_uid, Some(3));
}

const DISTINCT_CALENDARS_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>Distinct calendars</Name>
  <StartDate>2026-09-04T16:00:00</StartDate>
  <MinutesPerDay>480</MinutesPerDay>
  <CalendarUID>1</CalendarUID>
  <Calendars>
    <Calendar><UID>1</UID><Name>Project 8h</Name><IsBaseCalendar>1</IsBaseCalendar><WeekDays>
      <WeekDay><DayType>2</DayType><DayWorking>1</DayWorking><WorkingTimes><WorkingTime><FromTime>08:00:00</FromTime><ToTime>12:00:00</ToTime></WorkingTime><WorkingTime><FromTime>13:00:00</FromTime><ToTime>17:00:00</ToTime></WorkingTime></WorkingTimes></WeekDay>
      <WeekDay><DayType>3</DayType><DayWorking>1</DayWorking><WorkingTimes><WorkingTime><FromTime>08:00:00</FromTime><ToTime>12:00:00</ToTime></WorkingTime><WorkingTime><FromTime>13:00:00</FromTime><ToTime>17:00:00</ToTime></WorkingTime></WorkingTimes></WeekDay>
      <WeekDay><DayType>4</DayType><DayWorking>1</DayWorking><WorkingTimes><WorkingTime><FromTime>08:00:00</FromTime><ToTime>12:00:00</ToTime></WorkingTime><WorkingTime><FromTime>13:00:00</FromTime><ToTime>17:00:00</ToTime></WorkingTime></WorkingTimes></WeekDay>
      <WeekDay><DayType>5</DayType><DayWorking>1</DayWorking><WorkingTimes><WorkingTime><FromTime>08:00:00</FromTime><ToTime>12:00:00</ToTime></WorkingTime><WorkingTime><FromTime>13:00:00</FromTime><ToTime>17:00:00</ToTime></WorkingTime></WorkingTimes></WeekDay>
      <WeekDay><DayType>6</DayType><DayWorking>1</DayWorking><WorkingTimes><WorkingTime><FromTime>08:00:00</FromTime><ToTime>12:00:00</ToTime></WorkingTime><WorkingTime><FromTime>13:00:00</FromTime><ToTime>17:00:00</ToTime></WorkingTime></WorkingTimes></WeekDay>
    </WeekDays></Calendar>
    <Calendar><UID>2</UID><Name>Task Monday 10-14</Name><IsBaseCalendar>0</IsBaseCalendar><BaseCalendarUID>1</BaseCalendarUID><WeekDays>
      <WeekDay><DayType>2</DayType><DayWorking>1</DayWorking><WorkingTimes><WorkingTime><FromTime>10:00:00</FromTime><ToTime>14:00:00</ToTime></WorkingTime></WorkingTimes></WeekDay>
    </WeekDays></Calendar>
    <Calendar><UID>3</UID><Name>Resource 6h</Name><IsBaseCalendar>0</IsBaseCalendar><BaseCalendarUID>1</BaseCalendarUID><WeekDays>
      <WeekDay><DayType>2</DayType><DayWorking>1</DayWorking><WorkingTimes><WorkingTime><FromTime>09:00:00</FromTime><ToTime>15:00:00</ToTime></WorkingTime></WorkingTimes></WeekDay>
    </WeekDays></Calendar>
  </Calendars>
  <Tasks>
    <Task><UID>1</UID><Name>Project calendar task</Name><WBS>1</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-04T16:00:00</Start><Duration>PT4H</Duration></Task>
    <Task><UID>7</UID><Name>Task calendar task</Name><WBS>2</WBS><OutlineLevel>1</OutlineLevel><CalendarUID>2</CalendarUID><Start>2026-09-04T16:00:00</Start><Duration>PT4H</Duration></Task>
  </Tasks>
  <Resources>
    <Resource><UID>7</UID><Name>Crew</Name><Type>1</Type><CalendarUID>3</CalendarUID><MaxUnits>1</MaxUnits></Resource>
  </Resources>
</Project>"#;
