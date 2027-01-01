use chrono::{DateTime, Duration, NaiveDate, Utc};
use rust_decimal::Decimal;
use uuid::Uuid;

use super::{timeclock_row_id, FixtureScope};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixtureEmployee {
    pub id: Uuid,
    pub name: &'static str,
    pub email: &'static str,
    pub department: &'static str,
    pub role: &'static str,
    pub hired_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixturePunch {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub kind: &'static str,
    pub at: DateTime<Utc>,
    pub notes: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixtureRecord {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub date: NaiveDate,
    pub clock_in: DateTime<Utc>,
    pub clock_out: Option<DateTime<Utc>>,
    pub hours_worked: Decimal,
    pub status: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixtureOvertime {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub date: NaiveDate,
    pub hours: Decimal,
    pub reason: &'static str,
    pub status: &'static str,
    pub approved_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixtureReport {
    pub id: Uuid,
    pub period: String,
    pub total_hours: Decimal,
    pub overtime_hours: Decimal,
    pub employees: i64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixtureSchedule {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub weekday: i32,
    pub start_time: &'static str,
    pub end_time: &'static str,
    pub break_minutes: i32,
    pub effective_from: NaiveDate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixtureIdentityLink {
    pub id: Uuid,
    pub branch_id: Uuid,
    pub employee_id: Uuid,
    pub user_id: Uuid,
    pub relation: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixtureRule {
    pub id: Uuid,
    pub name: &'static str,
    pub weekly_threshold_hours: Decimal,
    pub daily_threshold_hours: Decimal,
    pub overtime_multiplier: Decimal,
    pub night_shift_multiplier: Decimal,
    pub holiday_multiplier: Decimal,
}

/// The full deterministic plan for one branch. Built without touching the DB
/// so the shape, scoping and idempotency keys are unit-testable offline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixturePlan {
    pub scope: FixtureScope,
    pub employees: Vec<FixtureEmployee>,
    pub punches: Vec<FixturePunch>,
    pub records: Vec<FixtureRecord>,
    pub overtime: Vec<FixtureOvertime>,
    pub report: FixtureReport,
    pub schedules: Vec<FixtureSchedule>,
    pub rule: FixtureRule,
    pub identity_link: Option<FixtureIdentityLink>,
}

fn at(today: NaiveDate, hour: u32, minute: u32) -> Option<DateTime<Utc>> {
    today
        .and_hms_opt(hour, minute, 0)
        .map(|naive| naive.and_utc())
}

fn capped_minutes(start: DateTime<Utc>, end: DateTime<Utc>, now: DateTime<Utc>) -> i64 {
    let stop = if end < now { end } else { now };
    if stop <= start {
        0
    } else {
        (stop - start).num_minutes().max(0)
    }
}

fn hours(minutes: i64) -> Decimal {
    (Decimal::from(minutes.max(0)) / Decimal::from(60)).round_dp(2)
}

impl FixturePlan {
    /// Builds the fixture relative to `now` (the workday date is `now`'s UTC
    /// date). Returns `None` only if the clock arithmetic is out of range.
    pub fn build(scope: FixtureScope, now: DateTime<Utc>) -> Option<Self> {
        let branch = scope.branch_id;
        let today = now.date_naive();
        let last_week_one = today - Duration::days(7);
        let last_week_two = today - Duration::days(8);

        let employee_one = timeclock_row_id(branch, "employee-1");
        let employee_two = timeclock_row_id(branch, "employee-2");
        let hired_at = at(today - Duration::days(180), 9, 0)?;
        let employees = vec![
            FixtureEmployee {
                id: employee_one,
                name: "Sample Employee One",
                email: "sample.employee1@example.com",
                department: "Operations",
                role: "Analyst",
                hired_at,
            },
            FixtureEmployee {
                id: employee_two,
                name: "Sample Employee Two",
                email: "sample.employee2@example.com",
                department: "Operations",
                role: "Coordinator",
                hired_at,
            },
        ];

        let mut punches = Vec::new();
        let mut push_punch = |key: &str,
                              employee_id: Uuid,
                              kind: &'static str,
                              when: DateTime<Utc>| {
            punches.push(FixturePunch {
                id: timeclock_row_id(branch, key),
                employee_id,
                kind,
                at: when,
                notes: None,
            });
        };

        // Employee one: a completed morning run (clocked out) followed by an
        // open run (clocked in). Employee two: an open break.
        let e1_in_1 = at(today, 6, 0)?;
        let e1_break_start = at(today, 9, 0)?;
        let e1_break_end = at(today, 9, 30)?;
        let e1_out_1 = at(today, 10, 0)?;
        let e1_in_2 = at(today, 10, 15)?;
        push_punch("today-e1-in-1", employee_one, "in", e1_in_1);
        push_punch("today-e1-break-start", employee_one, "break_start", e1_break_start);
        push_punch("today-e1-break-end", employee_one, "break_end", e1_break_end);
        push_punch("today-e1-out-1", employee_one, "out", e1_out_1);
        push_punch("today-e1-in-2", employee_one, "in", e1_in_2);

        let e2_in = at(today, 6, 5)?;
        let e2_break = at(today, 9, 45)?;
        push_punch("today-e2-in", employee_two, "in", e2_in);
        push_punch("today-e2-break-start", employee_two, "break_start", e2_break);

        let e1_last_in = at(last_week_one, 9, 0)?;
        let e1_last_bs = at(last_week_one, 12, 0)?;
        let e1_last_be = at(last_week_one, 13, 0)?;
        let e1_last_out = at(last_week_one, 17, 0)?;
        push_punch("lastweek-e1-in", employee_one, "in", e1_last_in);
        push_punch("lastweek-e1-break-start", employee_one, "break_start", e1_last_bs);
        push_punch("lastweek-e1-break-end", employee_one, "break_end", e1_last_be);
        push_punch("lastweek-e1-out", employee_one, "out", e1_last_out);

        let e2_last_in = at(last_week_two, 9, 0)?;
        let e2_last_bs = at(last_week_two, 12, 0)?;
        let e2_last_be = at(last_week_two, 13, 0)?;
        let e2_last_out = at(last_week_two, 18, 0)?;
        push_punch("lastweek-e2-in", employee_two, "in", e2_last_in);
        push_punch("lastweek-e2-break-start", employee_two, "break_start", e2_last_bs);
        push_punch("lastweek-e2-break-end", employee_two, "break_end", e2_last_be);
        push_punch("lastweek-e2-out", employee_two, "out", e2_last_out);

        let e1_today_minutes = capped_minutes(e1_in_1, e1_break_start, now)
            + capped_minutes(e1_break_end, e1_out_1, now)
            + capped_minutes(e1_in_2, now, now);
        let e2_today_minutes = capped_minutes(e2_in, e2_break, now);

        let records = vec![
            FixtureRecord {
                id: timeclock_row_id(branch, "record-e1-today"),
                employee_id: employee_one,
                date: today,
                clock_in: e1_in_1,
                clock_out: None,
                hours_worked: hours(e1_today_minutes),
                status: "open",
            },
            FixtureRecord {
                id: timeclock_row_id(branch, "record-e2-today"),
                employee_id: employee_two,
                date: today,
                clock_in: e2_in,
                clock_out: None,
                hours_worked: hours(e2_today_minutes),
                status: "open",
            },
            FixtureRecord {
                id: timeclock_row_id(branch, "record-e1-lastweek"),
                employee_id: employee_one,
                date: last_week_one,
                clock_in: e1_last_in,
                clock_out: Some(e1_last_out),
                hours_worked: Decimal::new(700, 2),
                status: "complete",
            },
            FixtureRecord {
                id: timeclock_row_id(branch, "record-e2-lastweek"),
                employee_id: employee_two,
                date: last_week_two,
                clock_in: e2_last_in,
                clock_out: Some(e2_last_out),
                hours_worked: Decimal::new(800, 2),
                status: "complete",
            },
        ];

        let approved_by = if scope.actor_id.is_nil() {
            None
        } else {
            Some(scope.actor_id)
        };
        let overtime = vec![
            FixtureOvertime {
                id: timeclock_row_id(branch, "overtime-pending"),
                employee_id: employee_one,
                date: today,
                hours: Decimal::new(150, 2),
                reason: "Month-end close support",
                status: "pending",
                approved_by: None,
                created_at: at(today, 10, 30)?,
            },
            FixtureOvertime {
                id: timeclock_row_id(branch, "overtime-approved"),
                employee_id: employee_two,
                date: last_week_two,
                hours: Decimal::new(200, 2),
                reason: "Inventory count",
                status: "approved",
                approved_by,
                created_at: at(last_week_two, 18, 30)?,
            },
        ];

        let report = FixtureReport {
            id: timeclock_row_id(branch, "report-current"),
            period: today.format("%Y-%m").to_string(),
            total_hours: Decimal::new(1500, 2),
            overtime_hours: Decimal::new(200, 2),
            employees: 2,
            created_at: at(today, 10, 35)?,
        };

        let effective_from = today - Duration::days(30);
        let mut schedules = Vec::new();
        for (tag, employee_id) in [("e1", employee_one), ("e2", employee_two)] {
            for weekday in 1..=5_i32 {
                schedules.push(FixtureSchedule {
                    id: timeclock_row_id(branch, &format!("schedule-{tag}-{weekday}")),
                    employee_id,
                    weekday,
                    start_time: "09:00",
                    end_time: "18:00",
                    break_minutes: 60,
                    effective_from,
                });
            }
        }

        let rule = FixtureRule {
            id: timeclock_row_id(branch, "overtime-rule-1"),
            name: "Sample CLT rule",
            weekly_threshold_hours: Decimal::new(4400, 2),
            daily_threshold_hours: Decimal::new(800, 2),
            overtime_multiplier: Decimal::new(150, 2),
            night_shift_multiplier: Decimal::new(120, 2),
            holiday_multiplier: Decimal::new(200, 2),
        };

        let identity_link = if scope.actor_id.is_nil() {
            None
        } else {
            Some(FixtureIdentityLink {
                id: timeclock_row_id(branch, "employee-link-1"),
                branch_id: branch,
                employee_id: employee_one,
                user_id: scope.actor_id,
                relation: "self",
            })
        };

        Some(Self {
            scope,
            employees,
            punches,
            records,
            overtime,
            report,
            schedules,
            rule,
            identity_link,
        })
    }

    /// Every row the fixture owns, for the branch sample-data ledger.
    pub fn rows(&self) -> Vec<(&'static str, Uuid)> {
        let mut rows = Vec::new();
        rows.extend(self.employees.iter().map(|row| ("hr_employees", row.id)));
        rows.extend(
            self.punches
                .iter()
                .map(|row| ("timeclock_events", row.id)),
        );
        rows.extend(
            self.records
                .iter()
                .map(|row| ("timeclock_records", row.id)),
        );
        rows.extend(
            self.overtime
                .iter()
                .map(|row| ("timeclock_overtime", row.id)),
        );
        rows.push(("timeclock_reports", self.report.id));
        rows.extend(
            self.schedules
                .iter()
                .map(|row| ("hr_schedules", row.id)),
        );
        rows.push(("hr_overtime_rules", self.rule.id));
        if let Some(link) = self.identity_link.as_ref() {
            rows.push(("timeclock_employee_links", link.id));
        }
        rows
    }
}
