//! Address namespace and reservation primitives for resumable signup (#4230).

use chrono::{DateTime, Utc};
use diesel::deserialize::QueryableByName;
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Text as SqlText, Timestamptz, Uuid as SqlUuid};
use diesel::RunQueryDsl;
use uuid::Uuid;

#[derive(QueryableByName)]
struct CountRow {
    #[diesel(sql_type = BigInt)]
    n: i64,
}

pub(super) fn routing_namespace_in_use(
    conn: &mut PgConnection,
    bot_slug: &str,
    bot_host: &str,
) -> Result<bool, String> {
    let bots: CountRow = diesel::sql_query(
        "SELECT COUNT(*) AS n FROM bots \
         WHERE is_active = true AND (LOWER(name) = LOWER($1) OR LOWER(slug) = LOWER($1))",
    )
    .bind::<SqlText, _>(bot_slug)
    .get_result(conn)
    .map_err(|e| format!("signup address bots check: {e}"))?;
    if bots.n > 0 {
        return Ok(true);
    }
    let domains: CountRow = diesel::sql_query(
        "SELECT COUNT(*) AS n FROM bot_domains WHERE LOWER(domain) = LOWER($1)",
    )
    .bind::<SqlText, _>(bot_host)
    .get_result(conn)
    .map_err(|e| format!("signup address domains check: {e}"))?;
    Ok(domains.n > 0)
}

pub(super) fn reserve_address(
    conn: &mut PgConnection,
    attempt_id: Uuid,
    host: &str,
    bot_slug: &str,
    now: DateTime<Utc>,
    expires_at: DateTime<Utc>,
) -> Result<usize, String> {
    diesel::sql_query(
        r#"INSERT INTO signup_address_reservations
               (host, attempt_id, bot_slug, status, expires_at, created_at, updated_at)
           VALUES ($1, $2, $3, 'reserved', $4, $5, $5)
           ON CONFLICT (host) DO UPDATE SET
               attempt_id = EXCLUDED.attempt_id,
               bot_slug = EXCLUDED.bot_slug,
               status = 'reserved',
               expires_at = EXCLUDED.expires_at,
               updated_at = EXCLUDED.updated_at
           WHERE signup_address_reservations.attempt_id = EXCLUDED.attempt_id
              OR signup_address_reservations.expires_at <= $5
              OR signup_address_reservations.status <> 'reserved'
              OR EXISTS (
                  SELECT 1 FROM signup_attempts old
                  WHERE old.id = signup_address_reservations.attempt_id
                    AND (old.status IN ('expired', 'cancelled') OR old.expires_at <= $5)
              )"#,
    )
    .bind::<SqlText, _>(host)
    .bind::<SqlUuid, _>(attempt_id)
    .bind::<SqlText, _>(bot_slug)
    .bind::<Timestamptz, _>(expires_at)
    .bind::<Timestamptz, _>(now)
    .execute(conn)
    .map_err(|e| format!("signup address reservation: {e}"))
}
