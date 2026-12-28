use super::*;

/// Seed the Time Clock overlay through the app-owned deterministic fixture.
/// Every row is derived from the sample branch, bot and actor, so rerunning
/// the common sample pack is safe and never duplicates fixture data.
pub(super) fn seed_timeclock(
    conn: &mut diesel::PgConnection,
    s: &Scopes,
) -> Result<(), String> {
    let scope = bottimeclock::FixtureScope::new(s.branch_id, s.bot_id, s.user_id);
    let summary = bottimeclock::seed_timeclock_fixture(conn, &scope)?;
    log::info!(
        "botsampledata: timeclock fixture rows={} inserted={}",
        summary.rows.len(),
        summary.inserted_rows
    );
    Ok(())
}
