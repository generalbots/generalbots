//! #4268 — committed Microsoft Project reference plan and mid-shift gate
//! fixture. Exercises XML import, exact gate instants, CPM dates, executive
//! milestone report, save/export and reopen/round-trip.
use super::*;

use crate::export::export_ms_project_xml;
use chrono::{NaiveDate, NaiveDateTime};

const REFERENCE_XML: &str = include_str!(
    "../../../../../scripts/botcheck/tests/fixtures/ms_project_reference_fixtures/ms_project_reference_plan.xml"
);
const REFERENCE_EXPECTED: &str = include_str!(
    "../../../../../scripts/botcheck/tests/fixtures/ms_project_reference_fixtures/ms_project_reference_expected.json"
);

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).expect("fixture date")
}

fn instant(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> NaiveDateTime {
    date(year, month, day)
        .and_hms_opt(hour, minute, 0)
        .expect("fixture time")
}

fn import_reference(xml: &str) -> ImportResult {
    ProjectImportService::new()
        .import(xml.as_bytes(), ImportOptions::default())
        .expect("reference plan must parse")
}

fn by_name<'a>(result: &'a ImportResult, name: &str) -> &'a ProjectTask {
    result
        .tasks
        .iter()
        .find(|task| task.name == name)
        .unwrap_or_else(|| panic!("missing task {name}"))
}

#[test]
fn ms_project_reference_plan_keeps_mid_shift_gate_instants_and_successor_finish() {
    let expected: serde_json::Value =
        serde_json::from_str(REFERENCE_EXPECTED).expect("reference expected JSON");
    let first = import_reference(REFERENCE_XML);

    assert_eq!(first.project.settings.hours_per_day, 8.0);
    assert_eq!(
        first.project.settings.working_days,
        vec![
            Weekday::Monday,
            Weekday::Tuesday,
            Weekday::Wednesday,
            Weekday::Thursday,
            Weekday::Friday,
        ]
    );
    assert!(first.project.settings.holidays.contains(&date(2026, 9, 7)));
    assert_eq!(first.project.settings.project_start_datetime, Some(instant(2026, 9, 4, 9, 0)));

    let expected_by_name = expected["expected"]["by_name"]
        .as_object()
        .expect("expected task map");
    for (name, values) in expected_by_name {
        let task = by_name(&first, name);
        let start_text = values["start_datetime"].as_str().expect("expected start");
        let finish_text = values["finish_datetime"].as_str().expect("expected finish");
        assert_eq!(
            task.meta.start_datetime,
            Some(
                NaiveDateTime::parse_from_str(start_text, "%Y-%m-%dT%H:%M:%S")
                    .expect("expected start timestamp")
            ),
            "{name} exact start"
        );
        assert_eq!(
            task.meta.end_datetime,
            Some(
                NaiveDateTime::parse_from_str(finish_text, "%Y-%m-%dT%H:%M:%S")
                    .expect("expected finish timestamp")
            ),
            "{name} exact finish"
        );
        assert_eq!(
            task.duration_working_minutes,
            Some(values["duration_working_minutes"].as_u64().expect("minutes") as u32),
            "{name} working minutes"
        );
        assert_eq!(
            task.duration_days,
            values["duration_days"].as_u64().expect("days") as u32,
            "{name} duration days"
        );
    }

    let first_a = by_name(&first, "A");
    let first_gate = by_name(&first, "Approval Gate");
    let first_b = by_name(&first, "B");
    assert!(first_gate.is_milestone);
    assert_eq!(first_gate.task_type, TaskType::Milestone);
    assert_eq!(first_gate.duration_working_minutes, Some(0));
    assert_eq!(first_gate.dependencies.len(), 1);
    assert_eq!(first_gate.dependencies[0].predecessor_id, first_a.id);
    assert_eq!(
        first_gate.dependencies[0].dependency_type,
        DependencyType::FinishToStart
    );
    assert_eq!(first_gate.dependencies[0].lag_days, 0);
    assert_eq!(first_b.dependencies.len(), 1);
    assert_eq!(first_b.dependencies[0].predecessor_id, first_gate.id);
    assert_eq!(first_b.dependencies[0].dependency_type, DependencyType::FinishToStart);

    let schedule = crate::analysis::schedule::build_schedule_with_finish(
        &first.tasks,
        &first.project.settings,
        first.project.start_date,
        first.project.end_date,
    );
    let scheduled_a = schedule.tasks.get(&first_a.id).expect("A schedule");
    let scheduled_gate = schedule.tasks.get(&first_gate.id).expect("gate schedule");
    let scheduled_b = schedule.tasks.get(&first_b.id).expect("B schedule");
    assert_eq!(scheduled_a.early_finish, date(2026, 9, 4));
    assert_eq!(scheduled_gate.early_start, date(2026, 9, 4));
    assert_eq!(scheduled_gate.early_finish, date(2026, 9, 4));
    assert_eq!(scheduled_gate.total_float_days, 0);
    assert!(scheduled_gate.is_critical);
    assert_eq!(scheduled_b.early_start, date(2026, 9, 8));
    assert_eq!(scheduled_b.early_finish, date(2026, 9, 8));
    assert_eq!(
        schedule.critical_path(),
        vec![first_a.id, first_gate.id, first_b.id]
    );
    let expected_finish = expected["expected"]["project_finish"]
        .as_str()
        .expect("project finish");
    assert_eq!(schedule.project_end.to_string(), expected_finish.to_string());

    let report =
        crate::milestone_report::build_executive_milestone_report(&first.project, &first.tasks);
    let gate_row = report
        .milestones
        .iter()
        .find(|row| row.name == "Approval Gate")
        .expect("executive milestone row");
    assert_eq!(gate_row.start_datetime, Some(instant(2026, 9, 4, 14, 0)));
    assert_eq!(gate_row.finish_datetime, Some(instant(2026, 9, 4, 14, 0)));
    assert_eq!(gate_row.duration_working_minutes, Some(0));
    assert_eq!(gate_row.duration_days, 0);
    assert!(gate_row.is_critical);
    assert_eq!(gate_row.successor_finish_date, Some(date(2026, 9, 8)));
    assert_eq!(
        gate_row.successor_finish_datetime,
        Some(instant(2026, 9, 8, 12, 0))
    );
    assert_eq!(gate_row.successors.len(), 1);
    assert_eq!(gate_row.successors[0].name, "B");

    let markdown =
        crate::milestone_report::export_executive_milestone_report_markdown(&report);
    assert!(markdown.contains("Executive milestone report"));
    assert!(markdown.contains("Approval Gate"));
    assert!(markdown.contains("2026-09-04T14:00:00"));
    assert!(markdown.contains("2026-09-08T12:00:00"));

    let xml = export_ms_project_xml(
        &first.project,
        &first.tasks,
        &first.resources,
        &first.assignments,
    )
    .expect("MS Project XML export");
    assert!(xml.contains("<Start>2026-09-04T09:00:00</Start>"));
    assert!(xml.contains("<Finish>2026-09-04T14:00:00</Finish>"));
    assert!(xml.contains("<Start>2026-09-04T14:00:00</Start>"));
    assert!(xml.contains("<Finish>2026-09-04T14:00:00</Finish>"));
    assert!(xml.contains("<Start>2026-09-08T08:00:00</Start>"));
    assert!(xml.contains("<Finish>2026-09-08T12:00:00</Finish>"));
    assert!(xml.contains("<Duration>PT0H</Duration>"));
    assert!(xml.contains("<Milestone>1</Milestone>"));

    let reopened = import_reference(&xml);
    let reopened_gate = by_name(&reopened, "Approval Gate");
    let reopened_b = by_name(&reopened, "B");
    assert_eq!(
        reopened_gate.meta.start_datetime,
        Some(instant(2026, 9, 4, 14, 0))
    );
    assert_eq!(
        reopened_gate.meta.end_datetime,
        Some(instant(2026, 9, 4, 14, 0))
    );
    assert_eq!(reopened_gate.duration_working_minutes, Some(0));
    assert_eq!(
        reopened_b.meta.start_datetime,
        Some(instant(2026, 9, 8, 8, 0))
    );
    assert_eq!(
        reopened_b.meta.end_datetime,
        Some(instant(2026, 9, 8, 12, 0))
    );
    assert!(reopened.project.settings.holidays.contains(&date(2026, 9, 7)));
    let reopened_schedule = crate::analysis::schedule::build_schedule_with_finish(
        &reopened.tasks,
        &reopened.project.settings,
        reopened.project.start_date,
        reopened.project.end_date,
    );
    let reopened_b_row = reopened_schedule
        .tasks
        .get(&reopened_b.id)
        .expect("reopened B schedule");
    assert_eq!(reopened_b_row.early_start, date(2026, 9, 8));
    assert_eq!(reopened_b_row.early_finish, date(2026, 9, 8));
    let reopened_report = crate::milestone_report::build_executive_milestone_report(
        &reopened.project,
        &reopened.tasks,
    );
    let reopened_row = reopened_report
        .milestones
        .iter()
        .find(|row| row.name == "Approval Gate")
        .expect("reopened milestone row");
    assert_eq!(
        reopened_row.successor_finish_datetime,
        Some(instant(2026, 9, 8, 12, 0))
    );
}
