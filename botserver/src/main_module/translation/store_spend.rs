//! Per-account spend ledger (#3096).
//!
//! Budget accounting needs a number that survives a restart and a run that
//! cannot quietly exceed its cap. Every model call is estimated in micro-USD,
//! charged to today's row of this ledger and compared with the run's cap before
//! the next batch starts, so a cap is a promise the server keeps rather than a
//! warning in the browser.

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Text};
use diesel::PgConnection;

#[derive(QueryableByName)]
struct SpendRow {
    #[diesel(sql_type = BigInt)]
    spent_micro: i64,
}

/// Charges today's spend for one account and reports the new total.
///
/// The statement upserts, so two runs charging at the same moment add up rather
/// than overwrite each other.
pub fn charge_spend(
    conn: &mut PgConnection,
    owner_id: &str,
    amount_micro: i64,
) -> Result<i64, diesel::result::Error> {
    diesel::sql_query(
        "INSERT INTO translation_spend (owner_id, spent_micro) VALUES ($1, $2) \
         ON CONFLICT (owner_id, day) DO UPDATE \
         SET spent_micro = translation_spend.spent_micro + EXCLUDED.spent_micro \
         RETURNING spent_micro",
    )
    .bind::<Text, _>(owner_id)
    .bind::<BigInt, _>(amount_micro.max(0))
    .get_result::<SpendRow>(conn)
    .map(|row| row.spent_micro)
}

/// Today's spend for one account. No row yet answers zero, which is what a
/// caller who has never run a translation sees.
pub fn spend_today(conn: &mut PgConnection, owner_id: &str) -> Result<i64, diesel::result::Error> {
    diesel::sql_query(
        "SELECT spent_micro FROM translation_spend \
         WHERE owner_id = $1 AND day = CURRENT_DATE",
    )
    .bind::<Text, _>(owner_id)
    .get_result::<SpendRow>(conn)
    .optional()
    .map(|row| row.map_or(0, |row| row.spent_micro))
}
