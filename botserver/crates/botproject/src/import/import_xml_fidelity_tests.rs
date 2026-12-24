//! #3726 — an independently authored MS Project XML fixture exercises the
//! parts of the schedule the model can preserve (working hours, working week,
//! exact duration and lag) and the parts it cannot (times of day, holidays,
//! extra calendars, resource calendars), which must be disclosed.
use super::*;

use crate::export::export_ms_project_xml;

const FIXTURE: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>Fidelity fixture</Name>
  <StartDate>2026-09-01T09:30:00Z</StartDate>
  <FinishDate>2026-09-04T13:30:00</FinishDate>
  <MinutesPerDay>360</MinutesPerDay>
  <CalendarUID>2</CalendarUID>
  <Calendars>
    <Calendar>
      <UID>1</UID>
      <Name>Standard eight hour</Name>
      <IsBaseCalendar>1</IsBaseCalendar>
      <BaseCalendarUID>-1</BaseCalendarUID>
      <WeekDays>
        <WeekDay><DayType>2</DayType><DayWorking>1</DayWorking>
          <WorkingTimes>
            <WorkingTime><FromTime>08:00:00</FromTime><ToTime>12:00:00</ToTime></WorkingTime>
            <WorkingTime><FromTime>13:00:00</FromTime><ToTime>17:00:00</ToTime></WorkingTime>
          </WorkingTimes>
        </WeekDay>
        <WeekDay><DayType>3</DayType><DayWorking>1</DayWorking>
          <WorkingTimes>
            <WorkingTime><FromTime>08:00:00</FromTime><ToTime>12:00:00</ToTime></WorkingTime>
            <WorkingTime><FromTime>13:00:00</FromTime><ToTime>17:00:00</ToTime></WorkingTime>
          </WorkingTimes>
        </WeekDay>
      </WeekDays>
    </Calendar>
    <Calendar>
      <UID>2</UID>
      <Name>Six hour</Name>
      <IsBaseCalendar>0</IsBaseCalendar>
      <BaseCalendarUID>1</BaseCalendarUID>
      <WeekDays>
        <WeekDay><DayType>2</DayType><DayWorking>1</DayWorking>
          <WorkingTimes>
            <WorkingTime><FromTime>08:00:00</FromTime><ToTime>11:00:00</ToTime></WorkingTime>
            <WorkingTime><FromTime>12:00:00</FromTime><ToTime>15:00:00</ToTime></WorkingTime>
          </WorkingTimes>
        </WeekDay>
        <WeekDay><DayType>3</DayType><DayWorking>1</DayWorking>
          <WorkingTimes>
            <WorkingTime><FromTime>08:00:00</FromTime><ToTime>11:00:00</ToTime></WorkingTime>
            <WorkingTime><FromTime>12:00:00</FromTime><ToTime>15:00:00</ToTime></WorkingTime>
          </WorkingTimes>
        </WeekDay>
        <WeekDay><DayType>4</DayType><DayWorking>1</DayWorking>
          <WorkingTimes>
            <WorkingTime><FromTime>08:00:00</FromTime><ToTime>11:00:00</ToTime></WorkingTime>
            <WorkingTime><FromTime>12:00:00</FromTime><ToTime>15:00:00</ToTime></WorkingTime>
          </WorkingTimes>
        </WeekDay>
        <WeekDay><DayType>5</DayType><DayWorking>1</DayWorking>
          <WorkingTimes>
            <WorkingTime><FromTime>08:00:00</FromTime><ToTime>11:00:00</ToTime></WorkingTime>
            <WorkingTime><FromTime>12:00:00</FromTime><ToTime>15:00:00</ToTime></WorkingTime>
          </WorkingTimes>
        </WeekDay>
        <WeekDay><DayType>6</DayType><DayWorking>1</DayWorking>
          <WorkingTimes>
            <WorkingTime><FromTime>08:00:00</FromTime><ToTime>11:00:00</ToTime></WorkingTime>
            <WorkingTime><FromTime>12:00:00</FromTime><ToTime>15:00:00</ToTime></WorkingTime>
          </WorkingTimes>
        </WeekDay>
      </WeekDays>
      <Exceptions>
        <Exception><Name>Half-day holiday</Name></Exception>
      </Exceptions>
    </Calendar>
  </Calendars>
  <Tasks>
    <Task>
      <UID>1</UID>
      <Name>Design</Name>
      <WBS>1</WBS>
      <OutlineLevel>1</OutlineLevel>
      <Start>2026-09-01T09:30:00Z</Start>
      <Finish>2026-09-01T13:30:00</Finish>
      <Duration>PT4H</Duration>
      <Work>PT4H</Work>
      <PercentComplete>50</PercentComplete>
    </Task>
    <Task>
      <UID>2</UID>
      <Name>Go live</Name>
      <WBS>2</WBS>
      <OutlineLevel>1</OutlineLevel>
      <Start>2026-09-03T00:00:00</Start>
      <Finish>2026-09-03T00:00:00</Finish>
      <Duration>PT0H0M0S</Duration>
      <Milestone>1</Milestone>
      <PredecessorLink>
        <PredecessorUID>1</PredecessorUID>
        <Type>1</Type>
        <LinkLag>1800</LinkLag>
      </PredecessorLink>
    </Task>
  </Tasks>
  <Resources>
    <Resource>
      <UID>1</UID>
      <Name>Ana</Name>
      <Type>1</Type>
      <CalendarUID>1</CalendarUID>
    </Resource>
    <Resource>
      <UID>2</UID>
      <Name>Beto</Name>
      <Type>1</Type>
      <CalendarUID>2</CalendarUID>
    </Resource>
  </Resources>
  <Assignments>
    <Assignment>
      <UID>1</UID>
      <TaskUID>1</TaskUID>
      <ResourceUID>1</ResourceUID>
      <Units>1</Units>
      <Work>PT4H</Work>
      <Start>2026-09-01T09:30:00</Start>
      <Finish>2026-09-01T13:30:00</Finish>
    </Assignment>
  </Assignments>
  <Baseline><Number>0</Number></Baseline>
</Project>"#;

fn import(xml: &str) -> ImportResult {
    ProjectImportService::new()
        .import(xml.as_bytes(), ImportOptions::default())
        .expect("fixture must parse")
}

fn has_warning(result: &ImportResult, code: &str) -> bool {
    result.warnings.iter().any(|warning| warning.code == code)
}

#[test]
fn a_six_hour_calendar_keeps_hours_and_working_week() {
    let result = import(FIXTURE);
    assert_eq!(result.project.settings.hours_per_day, 6.0);
    assert_eq!(result.project.settings.source_calendar_uid, Some(2));
    assert_eq!(
        result.project.settings.source_calendar_name.as_deref(),
        Some("Six hour")
    );
    assert_eq!(
        result.project.settings.working_days,
        vec![
            Weekday::Monday,
            Weekday::Tuesday,
            Weekday::Wednesday,
            Weekday::Thursday,
            Weekday::Friday,
        ]
    );
}

#[test]
fn a_four_hour_task_keeps_exact_minutes_and_a_zero_milestone_stays_zero() {
    let result = import(FIXTURE);
    let design = result
        .tasks
        .iter()
        .find(|task| task.name == "Design")
        .expect("design task");
    assert_eq!(design.duration_working_minutes, Some(240));
    assert_eq!(design.duration_days, 1);
    assert_eq!(design.estimated_hours, Some(4.0));

    let milestone = result
        .tasks
        .iter()
        .find(|task| task.name == "Go live")
        .expect("milestone");
    assert_eq!(milestone.duration_working_minutes, Some(0));
    assert_eq!(milestone.duration_days, 0);
    assert!(milestone.is_milestone);
}

#[test]
fn a_half_day_lag_keeps_its_exact_ticks_and_discloses_the_day_value() {
    let result = import(FIXTURE);
    let milestone = result
        .tasks
        .iter()
        .find(|task| task.name == "Go live")
        .expect("milestone");
    assert_eq!(milestone.dependencies.len(), 1);
    let dependency = &milestone.dependencies[0];
    assert_eq!(dependency.lag_working_ticks, Some(1800));
    assert_eq!(dependency.lag_days, 0);
    assert!(has_warning(&result, "SUBDAY_LAG_KEPT"));
}

#[test]
fn times_and_calendars_are_preserved_while_unrepresentable_xml_is_disclosed() {
    let result = import(FIXTURE);
    assert!(!has_warning(&result, "PROJECT_START_TIME_DROPPED"));
    assert!(!has_warning(&result, "TASK_TIME_OF_DAY_DROPPED"));
    assert!(has_warning(&result, "TIMEZONE_OFFSET_DROPPED"));
    assert!(has_warning(&result, "SUBDAY_DURATION_KEPT"));
    // The fixture exception carries only a name, with no date range.
    assert!(has_warning(&result, "CALENDAR_EXCEPTIONS_IGNORED"));
    assert!(!has_warning(&result, "CALENDAR_OTHER_IGNORED"));
    assert!(!has_warning(&result, "RESOURCE_CALENDAR_IGNORED"));
    let start = chrono::NaiveDate::from_ymd_opt(2026, 9, 1)
        .and_then(|date| date.and_hms_opt(9, 30, 0));
    assert_eq!(result.project.settings.project_start_datetime, start);
    assert_eq!(result.project.settings.calendars.len(), 2);
    assert_eq!(result.project.settings.working_windows.len(), 10);
    assert_eq!(result.resources[0].meta.calendar_uid, Some(1));
    let design = result
        .tasks
        .iter()
        .find(|task| task.name == "Design")
        .expect("design task");
    assert_eq!(design.meta.start_datetime, start);
    assert_eq!(design.meta.end_datetime, start.map(|at| at + chrono::Duration::hours(4)));
}

#[test]
fn the_export_preserves_hours_calendar_exact_duration_lag_and_work() {
    let result = import(FIXTURE);
    let xml = export_ms_project_xml(
        &result.project,
        &result.tasks,
        &result.resources,
        &result.assignments,
    )
    .expect("MS Project XML export");
    assert!(xml.contains("<MinutesPerDay>360</MinutesPerDay>"));
    assert!(xml.contains("<CalendarUID>2</CalendarUID>"));
    assert!(xml.contains("<Name>Six hour</Name>"));
    assert!(xml.contains("<Duration>PT4H</Duration>"));
    assert!(xml.contains("<LinkLag>1800</LinkLag>"));
    assert!(xml.contains("<Work>PT4H</Work>"));
    assert!(xml.contains("<Start>2026-09-01T09:30:00</Start>"));
    assert!(xml.contains("<Finish>2026-09-01T13:30:00</Finish>"));
    assert!(xml.contains("<WorkingTimes><WorkingTime><FromTime>08:00:00</FromTime><ToTime>11:00:00</ToTime></WorkingTime>"));
}

#[test]
fn the_fixture_round_trips_import_export_import() {
    let first = import(FIXTURE);
    let xml = export_ms_project_xml(
        &first.project,
        &first.tasks,
        &first.resources,
        &first.assignments,
    )
    .expect("MS Project XML export");
    let second = import(&xml);
    assert_eq!(second.project.settings.hours_per_day, 6.0);
    assert_eq!(second.project.settings.source_calendar_uid, Some(2));
    assert_eq!(
        second.project.settings.working_days,
        first.project.settings.working_days
    );
    let design = second
        .tasks
        .iter()
        .find(|task| task.name == "Design")
        .expect("design task");
    assert_eq!(design.duration_working_minutes, Some(240));
    assert_eq!(design.meta.start_datetime, first.tasks.iter().find(|task| task.name == "Design").and_then(|task| task.meta.start_datetime));
    assert_eq!(design.meta.end_datetime, first.tasks.iter().find(|task| task.name == "Design").and_then(|task| task.meta.end_datetime));
    let milestone = second
        .tasks
        .iter()
        .find(|task| task.name == "Go live")
        .expect("milestone");
    assert_eq!(milestone.duration_working_minutes, Some(0));
    assert_eq!(milestone.dependencies[0].lag_working_ticks, Some(1800));
    assert_eq!(second.assignments[0].work_hours, 4.0);
}

#[test]
fn a_simple_eight_hour_whole_day_schedule_has_no_fidelity_warning() {
    let xml = r#"<?xml version="1.0"?>
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>Simple</Name>
  <StartDate>2026-09-01T00:00:00</StartDate>
  <MinutesPerDay>480</MinutesPerDay>
  <Tasks>
    <Task><UID>1</UID><Name>A</Name><Start>2026-09-01T00:00:00</Start><Duration>PT8H</Duration></Task>
    <Task><UID>2</UID><Name>B</Name><Start>2026-09-02T00:00:00</Start><Duration>PT16H</Duration>
      <PredecessorLink><PredecessorUID>1</PredecessorUID><Type>1</Type><LinkLag>9600</LinkLag></PredecessorLink>
    </Task>
  </Tasks>
</Project>"#;
    let result = import(xml);
    assert_eq!(result.project.settings.hours_per_day, 8.0);
    assert_eq!(result.tasks[1].duration_days, 2);
    assert_eq!(result.tasks[1].duration_working_minutes, Some(960));
    assert_eq!(result.tasks[1].dependencies[0].lag_days, 2);
    assert_eq!(result.tasks[1].dependencies[0].lag_working_ticks, Some(9600));
    for code in [
        "SUBDAY_LAG_KEPT",
        "SUBDAY_DURATION_KEPT",
        "CALENDAR_OTHER_IGNORED",
        "CALENDAR_EXCEPTIONS_IGNORED",
    ] {
        assert!(!has_warning(&result, code), "unexpected warning {code}");
    }
}
