use super::*;

/// Seed the Automations overlay through the canonical deterministic fixture.
/// The fixture schedules stay paused with delivery disabled, so no run is
/// queued and no message is sent.
pub(super) fn seed_automations(
    conn: &mut diesel::PgConnection,
    s: &Scopes,
) -> Result<(), String> {
    let scope = crate::fixtures::FixtureScope {
        org_id: s.org_id,
        branch_id: s.branch_id,
        bot_id: s.bot_id,
        user_id: s.user_id,
    };
    let rows = crate::fixtures::automations::seed(conn, &scope)?;
    log::info!("botsampledata: automations fixture rows={}", rows.len());
    Ok(())
}
