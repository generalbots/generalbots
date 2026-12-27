//! Branch-scoped durable suppression lookup for list membership imports.

use diesel::prelude::*;
use diesel::PgConnection;
use diesel::sql_types::{Bool, Text, Uuid as SqlUuid};
use uuid::Uuid;

#[derive(diesel::QueryableByName)]
struct ExistsRow {
    #[diesel(sql_type = Bool)]
    exists: bool,
}

/// An email suppression row (`marketing_suppressions`) blocks re-subscribing
/// an imported address, even when the contact row is created for the first
/// time. Matches the normalized identity used by `marketing_contacts`.
pub(crate) fn email_suppressed(
    conn: &mut PgConnection,
    branch_id: Uuid,
    email: &str,
) -> Result<bool, diesel::result::Error> {
    diesel::sql_query(
        "SELECT EXISTS(\n\
         SELECT 1 FROM marketing_suppressions\n\
         WHERE branch_id = $1 AND lower(channel) = 'email'\n\
         AND lower(btrim(email)) = lower(btrim($2))) AS exists",
    )
    .bind::<SqlUuid, _>(branch_id)
    .bind::<Text, _>(email)
    .get_result::<ExistsRow>(conn)
    .map(|row| row.exists)
}
