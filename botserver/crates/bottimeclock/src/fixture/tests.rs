//! Offline tests for the Time Clock fixture plan (#4782).

use super::*;
use chrono::{DateTime, TimeZone, Utc};
use rust_decimal::Decimal;
use uuid::Uuid;

fn now() -> DateTime<Utc> {
    match Utc.with_ymd_and_hms(2026, 12, 27, 12, 0, 0).single() {
        Some(value) => value,
        None => {
            assert!(false, "fixed test timestamp is valid");
            Utc::now()
        }
    }
}

fn scope() -> FixtureScope {
    FixtureScope::new(
        Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003),
        Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0004),
        Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0010),
    )
}

fn plan() -> FixturePlan {
    match FixturePlan::build(scope(), now()) {
        Some(value) => value,
        None => {
            assert!(false, "fixture plan is built for the fixed timestamp");
            FixturePlan {
                scope: scope(),
                employees: Vec::new(),
                punches: Vec::new(),
                records: Vec::new(),
                overtime: Vec::new(),
                report: FixtureReport {
                    id: Uuid::nil(),
                    period: String::new(),
                    total_hours: Decimal::ZERO,
                    overtime_hours: Decimal::ZERO,
                    employees: 0,
                    created_at: now(),
                },
                schedules: Vec::new(),
                rule: FixtureRule {
                    id: Uuid::nil(),
                    name: "",
                    weekly_threshold_hours: Decimal::ZERO,
                    daily_threshold_hours: Decimal::ZERO,
                    overtime_multiplier: Decimal::ZERO,
                    night_shift_multiplier: Decimal::ZERO,
                    holiday_multiplier: Decimal::ZERO,
                },
                identity_link: None,
            }
        }
    }
}

#[test]
fn fixture_covers_the_required_mvp_rows() {
    let plan = plan();
    assert_eq!(plan.employees.len(), 2, "two HR employees");
    // Seven current punches include a second shift for employee one.
    // Each employee also has a complete four-punch day last week.
    assert_eq!(plan.punches.len(), 15, "today and last week punches");
    assert_eq!(plan.records.len(), 4, "open today + complete last week");
    assert_eq!(plan.overtime.len(), 2, "pending and approved overtime");
    assert_eq!(plan.schedules.len(), 10, "weekday schedules for both");
    assert_eq!(plan.report.employees, 2, "report counts both employees");

    for kind in ["in", "out", "break_start", "break_end"] {
        assert!(
            plan.punches.iter().any(|punch| punch.kind == kind),
            "fixture includes a {kind} punch"
        );
    }
    assert!(plan
        .records
        .iter()
        .any(|record| record.status == "complete" && record.clock_out.is_some()));
    assert!(plan
        .records
        .iter()
        .any(|record| record.status == "open" && record.clock_out.is_none()));
    assert!(plan.overtime.iter().any(|row| row.status == "pending"));
    assert!(plan.overtime.iter().any(|row| row.status == "approved"));
    assert_eq!(plan.rule.weekly_threshold_hours, Decimal::new(4400, 2));
    let link = plan.identity_link.as_ref().expect("sample actor employee link");
    assert_eq!(link.id, timeclock_row_id(scope().branch_id, "employee-link-1"));
    assert_eq!(link.branch_id, scope().branch_id);
    assert_eq!(link.employee_id, plan.employees[0].id);
    assert_eq!(link.user_id, scope().actor_id);
    assert_eq!(link.relation, "self");
    assert!(plan
        .rows()
        .contains(&("timeclock_employee_links", link.id)));
}

#[test]
fn fixture_skips_identity_link_without_an_actor() {
    let mut anonymous = scope();
    anonymous.actor_id = Uuid::nil();
    let plan = match FixturePlan::build(anonymous, now()) {
        Some(value) => value,
        None => {
            assert!(false, "fixture plan is built without an actor");
            return;
        }
    };
    assert!(plan.identity_link.is_none());
    assert!(!plan
        .rows()
        .iter()
        .any(|(table, _)| *table == "timeclock_employee_links"));
}

#[test]
fn fixture_rows_are_branch_scoped_deterministic_and_plain_data() {
    let first = plan();
    let second = plan();
    assert_eq!(first.rows(), second.rows(), "ids are deterministic");
    assert_eq!(
        first.employees[0].id,
        timeclock_row_id(scope().branch_id, "employee-1")
    );
    let other = FixtureScope::new(
        Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0099),
        scope().bot_id,
        scope().actor_id,
    );
    let other_plan = match FixturePlan::build(other, now()) {
        Some(value) => value,
        None => {
            assert!(false, "fixture plan is built for another branch");
            return;
        }
    };
    assert_ne!(
        first.employees[0].id, other_plan.employees[0].id,
        "branch changes the row ids"
    );
    for employee in &first.employees {
        assert!(employee.email.ends_with("@example.com"));
        assert!(employee.name.contains("Sample"));
    }
    let mut ids = first.rows().into_iter().map(|(_, id)| id).collect::<Vec<_>>();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), first.rows().len(), "row ids are unique");
    assert!(ids.iter().all(|id| !id.is_nil()));
}

#[test]
fn today_records_track_open_worked_minutes() {
    let plan = plan();
    let e1 = plan
        .records
        .iter()
        .find(|record| record.id == timeclock_row_id(scope().branch_id, "record-e1-today"));
    match e1 {
        Some(record) => {
            assert_eq!(record.status, "open");
            // 06:00-09:00 (180) + 09:30-10:00 (30) + 10:15-12:00 (105) = 315m.
            assert_eq!(record.hours_worked, Decimal::new(525, 2));
        }
        None => assert!(false, "employee one today record exists"),
    }
}
