use chrono::{DateTime, Utc};
use diesel::sql_types::{
    BigInt, Date, Integer, Nullable, Numeric, Text, Timestamptz, Uuid as SqlUuid,
};
use diesel::{PgConnection, RunQueryDsl};
use uuid::Uuid;

use super::{FixturePlan, FixtureScope};
use crate::employee_identity::ensure_identity_schema;
use crate::storage::ensure_schema_sync_conn;

/// One row owned by the fixture (for the branch sample-data ledger).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixtureRow {
    pub table: &'static str,
    pub id: Uuid,
}

/// Outcome of a fixture run. Re-running returns the same rows with
/// `inserted_rows == 0`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixtureSummary {
    pub rows: Vec<FixtureRow>,
    pub inserted_rows: usize,
}

const HR_DDL: &[&str] = &[
    "CREATE TABLE IF NOT EXISTS hr_employees (
        id UUID PRIMARY KEY,
        name TEXT NOT NULL,
        email TEXT NOT NULL DEFAULT '',
        department VARCHAR(100) NOT NULL DEFAULT '',
        role VARCHAR(100) NOT NULL DEFAULT '',
        status VARCHAR(30) NOT NULL DEFAULT 'active',
        hired_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
        created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
        updated_at TIMESTAMPTZ,
        branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'
    )",
    "ALTER TABLE hr_employees ADD COLUMN IF NOT EXISTS branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'",
    "ALTER TABLE hr_employees ADD COLUMN IF NOT EXISTS updated_at TIMESTAMPTZ",
    "CREATE TABLE IF NOT EXISTS hr_schedules (
        id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
        bot_id UUID NOT NULL,
        person_id UUID NOT NULL,
        weekday INTEGER NOT NULL,
        start_time TIME NOT NULL,
        end_time TIME NOT NULL,
        break_minutes INTEGER NOT NULL DEFAULT 60,
        effective_from DATE NOT NULL,
        effective_until DATE,
        created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
    )",
    "CREATE TABLE IF NOT EXISTS hr_overtime_rules (
        id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
        bot_id UUID NOT NULL,
        name VARCHAR(100) NOT NULL,
        weekly_threshold_hours NUMERIC(5,2) NOT NULL DEFAULT 44.0,
        daily_threshold_hours NUMERIC(5,2),
        overtime_multiplier NUMERIC(4,2) NOT NULL DEFAULT 1.5,
        night_shift_multiplier NUMERIC(4,2) NOT NULL DEFAULT 1.2,
        holiday_multiplier NUMERIC(4,2) NOT NULL DEFAULT 2.0,
        is_active BOOLEAN NOT NULL DEFAULT true,
        created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
    )",
];

fn execute_ddl(conn: &mut PgConnection) -> Result<(), String> {
    ensure_fixture_schema_on(conn).map_err(|error| error.to_string())
}

/// Creates the Time Clock and HR fixture tables on an existing connection.
/// Sample pack enablement calls this before its table preflight so a fresh
/// branch can seed the fixture and verified employee link idempotently.
pub fn ensure_fixture_schema_on(
    conn: &mut PgConnection,
) -> Result<(), diesel::result::Error> {
    ensure_schema_sync_conn(conn)?;
    ensure_identity_schema(conn)?;
    for sql in HR_DDL {
        diesel::sql_query(*sql).execute(conn)?;
    }
    Ok(())
}

fn count_inserted(result: Result<usize, diesel::result::Error>) -> Result<usize, String> {
    result.map_err(|error| error.to_string())
}

fn seed_employees(conn: &mut PgConnection, plan: &FixturePlan) -> Result<usize, String> {
    let mut inserted = 0;
    for employee in &plan.employees {
        let affected = count_inserted(
            diesel::sql_query(
                "INSERT INTO hr_employees
                 (id, name, email, department, role, status, hired_at, created_at, updated_at, branch_id)
                 VALUES ($1, $2, $3, $4, $5, 'active', $6, $6, $6, $7)
                 ON CONFLICT (id) DO NOTHING",
            )
            .bind::<SqlUuid, _>(employee.id)
            .bind::<Text, _>(employee.name)
            .bind::<Text, _>(employee.email)
            .bind::<Text, _>(employee.department)
            .bind::<Text, _>(employee.role)
            .bind::<Timestamptz, _>(employee.hired_at)
            .bind::<SqlUuid, _>(plan.scope.branch_id)
            .execute(conn),
        )?;
        inserted += affected;
    }
    Ok(inserted)
}

fn seed_punches(conn: &mut PgConnection, plan: &FixturePlan) -> Result<usize, String> {
    let mut inserted = 0;
    for punch in &plan.punches {
        let affected = count_inserted(
            diesel::sql_query(
                "INSERT INTO timeclock_events (id, employee_id, kind, ts, notes, branch_id)
                 VALUES ($1, $2, $3, $4, $5, $6)
                 ON CONFLICT (id) DO NOTHING",
            )
            .bind::<SqlUuid, _>(punch.id)
            .bind::<SqlUuid, _>(punch.employee_id)
            .bind::<Text, _>(punch.kind)
            .bind::<Timestamptz, _>(punch.at)
            .bind::<Nullable<Text>, _>(punch.notes)
            .bind::<SqlUuid, _>(plan.scope.branch_id)
            .execute(conn),
        )?;
        inserted += affected;
    }
    Ok(inserted)
}

fn seed_records(conn: &mut PgConnection, plan: &FixturePlan) -> Result<usize, String> {
    let mut inserted = 0;
    for record in &plan.records {
        let affected = count_inserted(
            diesel::sql_query(
                "INSERT INTO timeclock_records
                 (id, employee_id, date, clock_in, clock_out, hours_worked, status, branch_id)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
                 ON CONFLICT (id) DO NOTHING",
            )
            .bind::<SqlUuid, _>(record.id)
            .bind::<SqlUuid, _>(record.employee_id)
            .bind::<Date, _>(record.date)
            .bind::<Timestamptz, _>(record.clock_in)
            .bind::<Nullable<Timestamptz>, _>(record.clock_out)
            .bind::<Numeric, _>(record.hours_worked)
            .bind::<Text, _>(record.status)
            .bind::<SqlUuid, _>(plan.scope.branch_id)
            .execute(conn),
        )?;
        inserted += affected;
    }
    Ok(inserted)
}

fn seed_overtime(conn: &mut PgConnection, plan: &FixturePlan) -> Result<usize, String> {
    let mut inserted = 0;
    for request in &plan.overtime {
        let affected = count_inserted(
            diesel::sql_query(
                "INSERT INTO timeclock_overtime
                 (id, employee_id, date, hours, reason, status, approved_by, created_at, branch_id)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
                 ON CONFLICT (id) DO NOTHING",
            )
            .bind::<SqlUuid, _>(request.id)
            .bind::<SqlUuid, _>(request.employee_id)
            .bind::<Date, _>(request.date)
            .bind::<Numeric, _>(request.hours)
            .bind::<Text, _>(request.reason)
            .bind::<Text, _>(request.status)
            .bind::<Nullable<SqlUuid>, _>(request.approved_by)
            .bind::<Timestamptz, _>(request.created_at)
            .bind::<SqlUuid, _>(plan.scope.branch_id)
            .execute(conn),
        )?;
        inserted += affected;
    }
    Ok(inserted)
}

fn seed_report(conn: &mut PgConnection, plan: &FixturePlan) -> Result<usize, String> {
    let report = &plan.report;
    count_inserted(
        diesel::sql_query(
            "INSERT INTO timeclock_reports
             (id, period, total_hours, overtime_hours, employees, created_at, branch_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7)
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(report.id)
        .bind::<Text, _>(&report.period)
        .bind::<Numeric, _>(report.total_hours)
        .bind::<Numeric, _>(report.overtime_hours)
        .bind::<BigInt, _>(report.employees)
        .bind::<Timestamptz, _>(report.created_at)
        .bind::<SqlUuid, _>(plan.scope.branch_id)
        .execute(conn),
    )
}

fn seed_schedules(conn: &mut PgConnection, plan: &FixturePlan) -> Result<usize, String> {
    let mut inserted = 0;
    for schedule in &plan.schedules {
        let affected = count_inserted(
            diesel::sql_query(
                "INSERT INTO hr_schedules
                 (id, bot_id, person_id, weekday, start_time, end_time, break_minutes, effective_from, created_at)
                 VALUES ($1, $2, $3, $4, $5::time, $6::time, $7, $8, $9)
                 ON CONFLICT (id) DO NOTHING",
            )
            .bind::<SqlUuid, _>(schedule.id)
            .bind::<SqlUuid, _>(plan.scope.bot_id)
            .bind::<SqlUuid, _>(schedule.employee_id)
            .bind::<Integer, _>(schedule.weekday)
            .bind::<Text, _>(schedule.start_time)
            .bind::<Text, _>(schedule.end_time)
            .bind::<Integer, _>(schedule.break_minutes)
            .bind::<Date, _>(schedule.effective_from)
            .bind::<Timestamptz, _>(plan.report.created_at)
            .execute(conn),
        )?;
        inserted += affected;
    }
    Ok(inserted)
}

fn seed_rule(conn: &mut PgConnection, plan: &FixturePlan) -> Result<usize, String> {
    let rule = &plan.rule;
    count_inserted(
        diesel::sql_query(
            "INSERT INTO hr_overtime_rules
             (id, bot_id, name, weekly_threshold_hours, daily_threshold_hours,
              overtime_multiplier, night_shift_multiplier, holiday_multiplier, is_active, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, true, $9)
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(rule.id)
        .bind::<SqlUuid, _>(plan.scope.bot_id)
        .bind::<Text, _>(rule.name)
        .bind::<Numeric, _>(rule.weekly_threshold_hours)
        .bind::<Numeric, _>(rule.daily_threshold_hours)
        .bind::<Numeric, _>(rule.overtime_multiplier)
        .bind::<Numeric, _>(rule.night_shift_multiplier)
        .bind::<Numeric, _>(rule.holiday_multiplier)
        .bind::<Timestamptz, _>(plan.report.created_at)
        .execute(conn),
    )
}

/// Seeds the sample tenant's verified self link so the sample actor can create
/// task allocations for the first sample employee without weakening identity.
fn seed_identity_link(conn: &mut PgConnection, plan: &FixturePlan) -> Result<usize, String> {
    let Some(link) = plan.identity_link.as_ref() else {
        return Ok(0);
    };
    ensure_identity_schema(conn).map_err(|error| error.to_string())?;
    count_inserted(
        diesel::sql_query(
            "INSERT INTO timeclock_employee_links
             (id, branch_id, employee_id, user_id, relation, active)
             VALUES ($1, $2, $3, $4, $5, true)
             ON CONFLICT DO NOTHING",
        )
        .bind::<SqlUuid, _>(link.id)
        .bind::<SqlUuid, _>(link.branch_id)
        .bind::<SqlUuid, _>(link.employee_id)
        .bind::<SqlUuid, _>(link.user_id)
        .bind::<Text, _>(link.relation)
        .execute(conn),
    )
}

/// Seeds the Time Clock fixture for `scope` at the current time.
pub fn seed_timeclock_fixture(
    conn: &mut PgConnection,
    scope: &FixtureScope,
) -> Result<FixtureSummary, String> {
    seed_timeclock_fixture_at(conn, scope, Utc::now())
}

/// Same as [`seed_timeclock_fixture`] with an explicit time, for tests/tools.
pub fn seed_timeclock_fixture_at(
    conn: &mut PgConnection,
    scope: &FixtureScope,
    now: DateTime<Utc>,
) -> Result<FixtureSummary, String> {
    let plan = FixturePlan::build(*scope, now)
        .ok_or_else(|| "timeclock fixture: clock arithmetic out of range".to_string())?;
    execute_ddl(conn)?;
    let mut inserted_rows = 0;
    inserted_rows += seed_employees(conn, &plan)?;
    inserted_rows += seed_punches(conn, &plan)?;
    inserted_rows += seed_records(conn, &plan)?;
    inserted_rows += seed_overtime(conn, &plan)?;
    inserted_rows += seed_report(conn, &plan)?;
    inserted_rows += seed_schedules(conn, &plan)?;
    inserted_rows += seed_rule(conn, &plan)?;
    inserted_rows += seed_identity_link(conn, &plan)?;
    let rows: Vec<FixtureRow> = plan
        .rows()
        .into_iter()
        .map(|(table, id)| FixtureRow { table, id })
        .collect();
    Ok(FixtureSummary {
        rows,
        inserted_rows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::timeclock_row_id;
    use rust_decimal::Decimal;

    #[test]
    fn fixture_plan_owns_every_seeded_table() {
        let scope = FixtureScope::new(
            Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003),
            Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0004),
            Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0010),
        );
        let plan = match FixturePlan::build(scope, Utc::now()) {
            Some(value) => value,
            None => {
                assert!(false, "plan builds");
                return;
            }
        };
        let tables: Vec<&str> = plan.rows().into_iter().map(|(table, _)| table).collect();
        for table in [
            "hr_employees",
            "timeclock_events",
            "timeclock_records",
            "timeclock_overtime",
            "timeclock_reports",
            "hr_schedules",
            "hr_overtime_rules",
            "timeclock_employee_links",
        ] {
            assert!(tables.contains(&table), "fixture owns {table}");
        }
        let link = plan.identity_link.as_ref().expect("sample actor link");
        assert_eq!(link.employee_id, plan.employees[0].id);
        assert_eq!(link.user_id, plan.scope.actor_id);
        assert_eq!(link.relation, "self");
        assert_eq!(plan.schedules.len(), 10);
        assert_eq!(plan.rule.overtime_multiplier, Decimal::new(150, 2));
    }
}
