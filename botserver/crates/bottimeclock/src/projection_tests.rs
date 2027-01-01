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
    conn.batch_execute("CREATE TEMP TABLE backup AS SELECT * FROM tasks; DELETE FROM tasks;")
        .map_err(|e| e.to_string())?;
    assert!(apply(&mut conn).is_err());
    conn.batch_execute(
        "DO $$ BEGIN
            ASSERT NOT EXISTS (SELECT FROM timeclock_task_source_totals);
            ASSERT NOT EXISTS (SELECT FROM timeclock_allocations);
         END $$;
         INSERT INTO tasks SELECT * FROM backup;"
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
    ).map_err(|e| e.to_string())?;
    // The same task also has one hour on a different day.
    diesel::sql_query(
        "INSERT INTO timeclock_allocations
         SELECT $1, branch_id, source_task_id, employee_id, workday + 1, 60, 1, 'confirmed', now()
         FROM timeclock_allocations WHERE source_task_id = $2"
    )
    .bind::<diesel::sql_types::Uuid,_>(Uuid::new_v4())
    .bind::<diesel::sql_types::Uuid,_>(scope.task_a)
    .execute(&mut conn).map_err(|e| e.to_string())?;
    let synced = |conn: &mut diesel::PgConnection| {
        crate::allocation_sync::workday_allocations_synced_on(
            conn, scope.branch_id, scope.employee_id, day.workday, &result,
        ).map_err(|(_, message)| message)
    };
    assert!(!synced(&mut conn)?);
    apply(&mut conn).map_err(|(_, message)| message)?;
    assert!(synced(&mut conn)?);
    conn.batch_execute("DO $$ BEGIN ASSERT (SELECT sum(actual_hours) FROM tasks) = 13; END $$;")
        .map_err(|e| e.to_string())

}

#[test]
#[ignore = "requires TIMECLOCK_TEST_DATABASE_URL and PostgreSQL advisory locks"]
fn worker_lock_is_transaction_scoped_and_keyed_per_worker() -> Result<(), String> {
    use diesel::sql_types::{Bool, Uuid as SqlUuid};
    #[derive(diesel::QueryableByName)]
    struct Attempt {
        #[diesel(sql_type = Bool)]
        acquired: bool,
    }
    let url = std::env::var("TIMECLOCK_TEST_DATABASE_URL").map_err(|e| e.to_string())?;
    let mut owner = diesel::PgConnection::establish(&url).map_err(|e| e.to_string())?;
    let mut contender = diesel::PgConnection::establish(&url).map_err(|e| e.to_string())?;
    let branch = Uuid::new_v4();
    let worker = Uuid::new_v4();
    let mut try_lock = |employee: Uuid| {
        diesel::sql_query(
            "SELECT pg_try_advisory_xact_lock(hashtextextended($1::text || ':' || $2::text, 4531)) AS acquired",
        )
        .bind::<SqlUuid, _>(branch)
        .bind::<SqlUuid, _>(employee)
        .get_result::<Attempt>(&mut contender)
        .map(|attempt| attempt.acquired)
        .map_err(|e| e.to_string())
    };
    owner.batch_execute("BEGIN").map_err(|e| e.to_string())?;
    crate::allocation_sync::lock_worker_on(&mut owner, branch, worker).map_err(|(_, e)| e)?;
    assert!(!try_lock(worker)?);
    assert!(try_lock(Uuid::new_v4())?);
    owner.batch_execute("COMMIT").map_err(|e| e.to_string())?;
    assert!(try_lock(worker)?);
    Ok(())
}

#[test]
#[ignore = "requires TIMECLOCK_TEST_DATABASE_URL and PostgreSQL temporary tables"]
fn accepted_a_b_a_switches_advance_revision_when_minutes_do_not_change() -> Result<(), String> {
    let url = std::env::var("TIMECLOCK_TEST_DATABASE_URL").map_err(|e| e.to_string())?;
    let mut conn = diesel::PgConnection::establish(&url).map_err(|e| e.to_string())?;
    conn.batch_execute(
        "SET search_path = pg_temp;
         CREATE TEMP TABLE tasks (id uuid PRIMARY KEY, branch_id uuid, actual_hours float8);
         CREATE TEMP TABLE timeclock_allocations (
            id uuid PRIMARY KEY, branch_id uuid, source_task_id uuid, employee_id uuid,
            workday date, minutes integer, revision bigint, status text, updated_at timestamptz);
         CREATE TEMP TABLE timeclock_task_source_totals (
            branch_id uuid, task_id uuid, source_hours float8 NOT NULL DEFAULT 0,
            updated_at timestamptz, PRIMARY KEY(branch_id, task_id));"
    ).map_err(|e| e.to_string())?;
    let scope = scope();
    let workday = chrono::NaiveDate::from_ymd_opt(2026, 12, 19)
        .ok_or_else(|| "fixed test date is invalid".to_string())?;
    let start = workday.and_hms_opt(9, 0, 0)
        .ok_or_else(|| "fixed test time is invalid".to_string())?.and_utc();
    for task in [scope.task_a, scope.task_b] {
        diesel::sql_query("INSERT INTO tasks VALUES ($1, $2, 0)")
            .bind::<diesel::sql_types::Uuid, _>(task)
            .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
            .execute(&mut conn).map_err(|e| e.to_string())?;
    }
    let punches = vec![crate::workday_reconcile::SourcePunch::new(
        scope.branch_id, scope.employee_id, Uuid::new_v4(), PunchKind::In, start,
    )];
    let attributions = vec![
        TaskAttributionEvent::assign(
            scope.branch_id, scope.employee_id, workday, Uuid::new_v4(), scope.task_a, start,
        ),
        TaskAttributionEvent::assign(
            scope.branch_id, scope.employee_id, workday, Uuid::new_v4(), scope.task_b,
            start + chrono::Duration::seconds(10),
        ),
        TaskAttributionEvent::assign(
            scope.branch_id, scope.employee_id, workday, Uuid::new_v4(), scope.task_a,
            start + chrono::Duration::seconds(20),
        ),
    ];
    let project = |conn: &mut diesel::PgConnection, count: usize| {
        let now = start + chrono::Duration::seconds(20);
        let input = AllocationReconcileInput {
            branch_id: scope.branch_id,
            employee_id: scope.employee_id,
            workday,
            now,
            revision: count as u64 + 1,
            punches: &punches,
            attributions: &attributions[..count],
        };
        let result = reconcile_task_allocations(&input);
        crate::allocation_sync::sync_on_connection(
            conn, scope.branch_id, scope.employee_id, workday, &result,
        ).map_err(|(_, message)| message)
    };
    assert_eq!(project(&mut conn, 1)?, 2);
    assert_eq!(project(&mut conn, 2)?, 3);
    assert_eq!(project(&mut conn, 3)?, 4);
    assert_eq!(project(&mut conn, 3)?, 4);
    Ok(())
}
