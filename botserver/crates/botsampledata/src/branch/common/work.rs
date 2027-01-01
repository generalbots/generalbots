use super::*;
use diesel::sql_types::Jsonb;
use serde_json::json;

pub(super) fn seed_approvals(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let branch = scope.branch_id;
    let chain_id = row_id(branch, "approvals", "chain");
    sql_query(
        "INSERT INTO approval_chains \
         (id, name, bot_id, levels, stop_on_reject, require_all, description, created_at) \
         VALUES ($1, 'Sample Approval Chain', $2, '[{\"role\":\"review\"}]'::jsonb, true, false, \
                 'Sample approval chain', NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(chain_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .execute(conn)
    .map_err(|error| format!("approval chain: {error}"))?;
    record(conn, run, branch, "approvals", "approval_chains", chain_id)?;

    let request_id = row_id(branch, "approvals", "request");
    let session_id = row_id(branch, "approvals", "session");
    sql_query(
        "INSERT INTO approval_requests \
         (id, bot_id, session_id, initiated_by, approval_type, status, channel, recipient, \
          context, message, expires_at, created_at) \
         VALUES ($1, $2, $3, $4, 'sample_request', 'pending', 'sample', \
                 'sample-reviewer@example.com', '{}'::jsonb, 'Sample approval request', \
                 NOW() + INTERVAL '1 day', NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(request_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(session_id)
    .bind::<SqlUuid, _>(scope.user_id)
    .execute(conn)
    .map_err(|error| format!("approval request: {error}"))?;
    record(
        conn,
        run,
        branch,
        "approvals",
        "approval_requests",
        request_id,
    )?;
    Ok(2)
}

pub(super) fn seed_attendant(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let branch = scope.branch_id;
    let queue_id = row_id(branch, "attendant", "queue");
    sql_query(
        "INSERT INTO attendant_queues \
         (id, org_id, bot_id, branch_id, name, description, priority, max_wait_minutes, \
          auto_assign, working_hours, is_active, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'Sample Support', 'Sample support queue', 1, 10, true, \
                 '{}'::jsonb, true, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(queue_id)
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(branch)
    .execute(conn)
    .map_err(|error| format!("attendant queue: {error}"))?;
    record(
        conn,
        run,
        branch,
        "attendant",
        "attendant_queues",
        queue_id,
    )?;

    let handoff_id = row_id(branch, "attendant", "handoff");
    let session_id = row_id(branch, "attendant", "handoff-session");
    sql_query(
        "INSERT INTO handoff_queue \
         (id, bot_id, branch_id, session_id, user_id, topic, reason, priority, status, metadata, \
          created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, 'Sample handoff', 'Sample escalation', 'normal', 'queued', \
                 '{}'::jsonb, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(handoff_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(session_id)
    .bind::<SqlUuid, _>(scope.user_id)
    .execute(conn)
    .map_err(|error| format!("handoff queue: {error}"))?;
    record(conn, run, branch, "attendant", "handoff_queue", handoff_id)?;

    // The module transaction also repairs previously seeded queues. Bind the
    // expected IDs so an edited queue cannot redirect the sample ledger.
    sql_query(
        "SELECT set_config('gb.handoff_branch', $1::uuid::text, true), \
                set_config('gb.handoff_queue', $2::uuid::text, true), \
                set_config('gb.handoff_session', $3::uuid::text, true)",
    )
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(handoff_id)
    .bind::<SqlUuid, _>(session_id)
    .execute(conn)
    .map_err(|error| format!("handoff scope: {error}"))?;
    sql_query(include_str!("handoff_session.sql"))
        .execute(conn)
        .map_err(|error| format!("handoff session: {error}"))?;

    let event_id = row_id(branch, "attendant", "handoff-event");
    sql_query(
        "INSERT INTO handoff_events (id, handoff_id, kind, payload, actor_id, created_at) \
         VALUES ($1, $2, 'queued', '{}'::jsonb, $3, NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(event_id)
    .bind::<SqlUuid, _>(handoff_id)
    .bind::<SqlUuid, _>(scope.user_id)
    .execute(conn)
    .map_err(|error| format!("handoff event: {error}"))?;
    record(conn, run, branch, "attendant", "handoff_events", event_id)?;
    Ok(4)
}

pub(super) fn seed_projects(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let branch = scope.branch_id;
    let project_id = row_id(branch, "projects", "project");
    sql_query(
        "INSERT INTO projects \
         (id, org, name, project_type, deploy_target, environment, status, description, \
          created_at, updated_at) \
         VALUES ($1, $2, 'Sample Website Redesign', 'web', 'production', 'development', \
                 'active', 'Sample project', NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(project_id)
    .bind::<Text, _>(&scope.org_str)
    .execute(conn)
    .map_err(|error| format!("project: {error}"))?;
    record(conn, run, branch, "projects", "projects", project_id)?;

    let task_id = row_id(branch, "projects", "task");
    sql_query(
        "INSERT INTO project_tasks \
         (id, project_id, name, task_type, start_date, end_date, duration_days, percent_complete, \
          status, priority, assigned_to, wbs, outline_level, is_milestone, is_summary, \
          is_critical, created_at, updated_at) \
         VALUES ($1, $2, 'Sample project milestone', 'milestone', CURRENT_DATE::text, \
                 (CURRENT_DATE + 7)::text, 7, 0, 'not_started', 'medium', 'sample', '1.1', 1, \
                 false, false, false, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(task_id)
    .bind::<SqlUuid, _>(project_id)
    .execute(conn)
    .map_err(|error| format!("project task: {error}"))?;
    record(conn, run, branch, "projects", "project_tasks", task_id)?;

    // Keep the app-facing durable snapshot aligned with the typed Project
    // service fixture. The legacy rows above remain for older projections,
    // while the Project UI reads this complete, restart-safe payload.
    let owner_id = if scope.user_id.is_nil() {
        scope.bot_id
    } else {
        scope.user_id
    };
    let mut fixture = botproject::fixture::build_demo_fixture(scope.org_id, branch, owner_id)
        .map_err(|error| format!("project snapshot fixture: {error}"))?;
    // `seed_demo_fixture` normally gets revision 1 from the durable import
    // path. Branch packs write the snapshot directly, so keep the embedded
    // project revision consistent with the snapshot revision as well.
    fixture.project.revision = 1;
    let payload = json!({
        "revision": 1,
        "projects": [fixture.project],
        "tasks": fixture.tasks,
        "resources": fixture.resources,
        "assignments": fixture.assignments,
        "retained_sources": []
    });
    let snapshot_rows = sql_query(
        "INSERT INTO project_snapshots (org_id, payload, updated_at) \
         VALUES ($1, $2, NOW()) \
         ON CONFLICT (org_id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<Jsonb, _>(payload)
    .execute(conn)
    .map_err(|error| format!("project snapshot: {error}"))?;
    if snapshot_rows > 0 {
        record(
            conn,
            run,
            branch,
            "projects",
            "project_snapshots",
            scope.org_id,
        )?;
    }

    insert_execution_plan(conn, scope, run, "projects", "plan", "Sample plan checkpoint")?;
    Ok(3 + snapshot_rows)
}

fn insert_execution_plan(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
    module: &str,
    key: &str,
    intent: &str,
) -> Result<usize, String> {
    let id = row_id(scope.branch_id, module, key);
    sql_query(
        "INSERT INTO execution_plans \
         (id, bot_id, intent, intent_type, confidence, status, steps, context, created_at, \
          updated_at) \
         VALUES ($1, $2, $3, 'sample', 0.9, 'pending', '[]'::jsonb, '{}'::jsonb, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<Text, _>(intent)
    .execute(conn)
    .map_err(|error| format!("execution plan {key}: {error}"))?;
    record(
        conn,
        run,
        scope.branch_id,
        module,
        "execution_plans",
        id,
    )?;
    Ok(1)
}

pub(super) fn seed_tasks(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let mut rows = insert_task(
        conn,
        scope,
        run,
        "tasks",
        "sample-task",
        "Sample follow-up task",
    )?;
    rows += insert_task(conn, scope, run, "tasks", "collab-task", collab::TASKS_FIXTURE)?;
    let fixture_scope = crate::fixtures::FixtureScope {
        org_id: scope.org_id,
        branch_id: scope.branch_id,
        bot_id: scope.bot_id,
        user_id: scope.user_id,
    };
    let fixture_rows = crate::fixtures::tasks::seed(conn, &fixture_scope)?;
    for row in &fixture_rows {
        record(conn, run, scope.branch_id, "tasks", row.table, row.id)?;
    }
    rows += fixture_rows.len();
    Ok(rows)
}

fn insert_task(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
    module: &str,
    key: &str,
    title: &str,
) -> Result<usize, String> {
    let id = row_id(scope.branch_id, module, key);
    sql_query(
        "INSERT INTO tasks \
         (id, title, description, status, priority, assignee_id, reporter_id, tags, dependencies, \
          progress, branch_id, created_at, updated_at) \
         VALUES ($1, $2, 'Sample task', 'todo', 'medium', $3, $3, ARRAY['gb-sample'], \
                 ARRAY[]::uuid[], 0, $4, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<Text, _>(title)
    .bind::<SqlUuid, _>(scope.user_id)
    .bind::<SqlUuid, _>(scope.branch_id)
    .execute(conn)
    .map_err(|error| format!("task {key}: {error}"))?;
    record(conn, run, scope.branch_id, module, "tasks", id)?;
    Ok(1)
}

pub(crate) fn seed_tasks_delta(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
    module: &str,
    key: &str,
) -> Result<usize, String> {
    insert_task(
        conn,
        scope,
        run,
        module,
        key,
        "Personal productivity overlay task",
    )
}

pub(crate) fn seed_projects_delta(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
    module: &str,
    key: &str,
) -> Result<usize, String> {
    insert_execution_plan(
        conn,
        scope,
        run,
        module,
        key,
        "Code automation overlay plan",
    )
}
