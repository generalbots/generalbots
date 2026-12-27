use super::*;

pub(super) fn seed_analytics(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let branch = scope.branch_id;
    let dashboard_id = row_id(branch, "analytics", "dashboard");
    sql_query(
        "INSERT INTO dashboards \
         (id, org_id, bot_id, branch_id, owner_id, name, description, layout, refresh_interval, \
          is_public, is_template, tags, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, 'Sample Executive Overview', 'Sample KPIs', \
                 '{}'::jsonb, 300, true, false, ARRAY['sample','kpi'], NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(dashboard_id)
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(scope.user_id)
    .execute(conn)
    .map_err(|error| format!("analytics dashboard: {error}"))?;
    record(conn, run, branch, "analytics", "dashboards", dashboard_id)?;

    let widget_id = row_id(branch, "analytics", "widget");
    sql_query(
        "INSERT INTO dashboard_widgets \
         (id, dashboard_id, widget_type, title, position_x, position_y, width, height, config, \
          data_query, style, created_at, updated_at) \
         VALUES ($1, $2, 'kpi', 'Sample Revenue', 0, 0, 4, 3, '{}'::jsonb, NULL, '{}'::jsonb, \
                 NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(widget_id)
    .bind::<SqlUuid, _>(dashboard_id)
    .execute(conn)
    .map_err(|error| format!("analytics widget: {error}"))?;
    record(
        conn,
        run,
        branch,
        "analytics",
        "dashboard_widgets",
        widget_id,
    )?;

    let source_id = row_id(branch, "analytics", "source");
    sql_query(
        "INSERT INTO dashboard_data_sources \
         (id, org_id, bot_id, branch_id, name, description, source_type, connection, \
          schema_definition, refresh_schedule, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'Sample Sales Source', 'Sample data source', 'sample', \
                 '{}'::jsonb, '{}'::jsonb, 'daily', 'active', NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(source_id)
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(branch)
    .execute(conn)
    .map_err(|error| format!("analytics data source: {error}"))?;
    record(
        conn,
        run,
        branch,
        "analytics",
        "dashboard_data_sources",
        source_id,
    )?;
    Ok(3)
}

pub(super) fn seed_database(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    insert_query(
        conn,
        scope,
        run,
        "database",
        "recent-customers",
        "Recent sample customers",
        "SELECT * FROM xrm_contacts WHERE branch_id = $1 ORDER BY created_at DESC LIMIT 10;",
    )
}

fn insert_query(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
    module: &str,
    key: &str,
    name: &str,
    sql: &str,
) -> Result<usize, String> {
    let id = row_id(scope.branch_id, module, key);
    sql_query(
        "INSERT INTO database_saved_queries \
         (id, bot_id, branch_id, user_id, name, query_text, description, is_shared, created_at, \
          updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, 'Sample saved query', true, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(scope.branch_id)
    .bind::<SqlUuid, _>(scope.user_id)
    .bind::<Text, _>(name)
    .bind::<Text, _>(sql)
    .execute(conn)
    .map_err(|error| format!("database query {key}: {error}"))?;
    record(
        conn,
        run,
        scope.branch_id,
        module,
        "database_saved_queries",
        id,
    )?;
    Ok(1)
}

pub(super) fn seed_database_delta(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
    module: &str,
    key: &str,
) -> Result<usize, String> {
    insert_query(
        conn,
        scope,
        run,
        module,
        key,
        "Overlay sample reconciliation",
        "SELECT count(*) AS n FROM xrm_contacts WHERE branch_id = $1;",
    )
}
