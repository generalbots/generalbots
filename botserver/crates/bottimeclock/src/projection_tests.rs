use super::*;
use diesel::{connection::SimpleConnection, Connection, RunQueryDsl};

#[test]
#[ignore = "requires TIMECLOCK_TEST_DATABASE_URL and PostgreSQL temporary tables"]
fn failed_projection_rolls_back_and_retry_preserves_manual_hours() -> Result<(), String> {
    let url = std::env::var("TIMECLOCK_TEST_DATABASE_URL").map_err(|e| e.to_string())?;
    let mut conn = diesel::PgConnection::establish(&url).map_err(|e| e.to_string())?;
    conn.batch_execute(
        "SET search_path = pg_temp;
         CREATE TEMP TABLE tasks (id uuid PRIMARY KEY, branch_id uuid, actual_hours float8);
         CREATE TEMP TABLE timeclock_allocations (
            id uuid PRIMARY KEY, branch_id uuid, source_task_id uuid, employee_id uuid,
            workday date, minutes integer, revision bigint, status text, updated_at timestamptz);
         CREATE TEMP TABLE timeclock_task_source_totals (
            branch_id uuid, task_id uuid, source_hours float8, updated_at timestamptz,
            PRIMARY KEY(branch_id, task_id), CONSTRAINT fail_total CHECK (source_hours < 0));"
    ).map_err(|e| e.to_string())?;
    let scope = scope();
    let day = day_fixture(epic_reference_day(&scope, false));
    let result = reconcile(&scope, &day);
    for task in [scope.task_a, scope.task_b] {
        diesel::sql_query("INSERT INTO tasks VALUES ($1,$2,2)")
            .bind::<diesel::sql_types::Uuid,_>(task)
            .bind::<diesel::sql_types::Uuid,_>(scope.branch_id)
            .execute(&mut conn).map_err(|e| e.to_string())?;
    }
    let apply = |conn: &mut diesel::PgConnection| {
        crate::allocation_sync::sync_on_connection(
            conn, scope.branch_id, scope.employee_id, day.workday, &result,
        )
    };
    assert!(apply(&mut conn).is_err());
    conn.batch_execute(
        "DO $$ BEGIN
             ASSERT NOT EXISTS (SELECT FROM timeclock_allocations);
             ASSERT NOT EXISTS (SELECT FROM tasks WHERE actual_hours <> 2);
         END $$;
         ALTER TABLE timeclock_task_source_totals DROP CONSTRAINT fail_total;"
    ).map_err(|e| e.to_string())?;
    for _ in 0..2 {
        apply(&mut conn).map_err(|(_, message)| message)?;
    }
    conn.batch_execute(
        "DO $$ BEGIN
             ASSERT (SELECT sum(minutes) FROM timeclock_allocations) = 480;
             ASSERT (SELECT count(*) FROM timeclock_task_source_totals) = 2;
             ASSERT (SELECT sum(actual_hours) FROM tasks) = 12;
         END $$;"
    ).map_err(|e| e.to_string())
}
