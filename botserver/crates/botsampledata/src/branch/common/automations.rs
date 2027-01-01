use super::*;

/// Seed the Automations module from the canonical inactive fixture and record
/// every row in the branch sample ledger. The fixture never queues or sends;
/// its inserts stay idempotent with `ON CONFLICT (id) DO NOTHING`.
pub(super) fn seed(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let fixture_scope = crate::fixtures::FixtureScope {
        org_id: scope.org_id,
        branch_id: scope.branch_id,
        bot_id: scope.bot_id,
        user_id: scope.user_id,
    };
    let rows = crate::fixtures::automations::seed(conn, &fixture_scope)?;
    for row in &rows {
        record(
            conn,
            run,
            scope.branch_id,
            "automations",
            row.table,
            row.id,
        )?;
    }
    Ok(rows.len())
}
