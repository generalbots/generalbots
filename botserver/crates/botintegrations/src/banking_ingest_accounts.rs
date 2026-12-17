//! Stable feed-account identity mapping and balance persistence (#4387).

use botbanking::feed_model::FeedBalance;
use diesel::prelude::*;
use diesel::OptionalExtension;
use rust_decimal::Decimal;
use uuid::Uuid;

use crate::banking_core::mask_account;
use crate::error::IntegrationError;
use crate::scope::ConnectionScope;

use super::banking_ingest_util::decimal_from_minor;

pub fn local_account_for(
    conn: &mut diesel::PgConnection,
    scope: &ConnectionScope,
    connection_id: Uuid,
    provider_slug: &str,
    environment: &str,
    source_account_id: &str,
    currency: &str,
) -> Result<Uuid, IntegrationError> {
    #[derive(diesel::QueryableByName)]
    struct MapRow {
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
        local_account_id: Option<Uuid>,
    }
    let existing: Option<MapRow> = diesel::sql_query(
        "SELECT local_account_id FROM banking_feed_accounts \
         WHERE branch_id = $1 AND provider_slug = $2 AND environment = $3 \
           AND external_account_id = $4 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
    .bind::<diesel::sql_types::Text, _>(provider_slug)
    .bind::<diesel::sql_types::Text, _>(environment)
    .bind::<diesel::sql_types::Text, _>(source_account_id)
    .get_result(conn)
    .optional()?;
    let masked = mask_account(source_account_id);
    let local_account = match existing.and_then(|row| row.local_account_id) {
        Some(id) => id,
        None => {
            let id = Uuid::new_v4();
            diesel::sql_query(
                "INSERT INTO banking_accounts \
                 (id, branch_id, bank, agency, account_number, account_type, balance, currency, \
                  last_sync, status, provider_id, timezone, last_sync_attempt_at, \
                  last_sync_outcome, last_sync_error, last_verified_sync_at) \
                 VALUES ($1, $2, $3, '', $4, 'checking', 0, $5, NULL, 'active', $3, 'UTC', \
                  NULL, 'never_synced', NULL, NULL)",
            )
            .bind::<diesel::sql_types::Uuid, _>(id)
            .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
            .bind::<diesel::sql_types::Text, _>(provider_slug)
            .bind::<diesel::sql_types::Text, _>(&masked)
            .bind::<diesel::sql_types::Text, _>(currency)
            .execute(conn)?;
            id
        }
    };
    diesel::sql_query(
        "INSERT INTO banking_feed_accounts \
         (id, connection_id, org_id, branch_id, bot_id, owner_user_id, provider_slug, \
          environment, external_account_id, local_account_id, masked_label, currency) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12) \
         ON CONFLICT (branch_id, provider_slug, environment, external_account_id) DO UPDATE SET \
          connection_id = EXCLUDED.connection_id, \
          local_account_id = COALESCE(banking_feed_accounts.local_account_id, EXCLUDED.local_account_id), \
          masked_label = CASE WHEN banking_feed_accounts.masked_label = '' THEN EXCLUDED.masked_label ELSE banking_feed_accounts.masked_label END, \
          currency = EXCLUDED.currency, updated_at = NOW()",
    )
    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
    .bind::<diesel::sql_types::Uuid, _>(connection_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.org_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.bot_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.owner_user_id())
    .bind::<diesel::sql_types::Text, _>(provider_slug)
    .bind::<diesel::sql_types::Text, _>(environment)
    .bind::<diesel::sql_types::Text, _>(source_account_id)
    .bind::<diesel::sql_types::Uuid, _>(local_account)
    .bind::<diesel::sql_types::Text, _>(&masked)
    .bind::<diesel::sql_types::Text, _>(currency)
    .execute(conn)?;
    Ok(local_account)
}

pub fn persist_balances(
    conn: &mut diesel::PgConnection,
    scope: &ConnectionScope,
    connection_id: Uuid,
    environment: &str,
    balances: &[FeedBalance],
) -> Result<(), IntegrationError> {
    for balance in balances {
        let available: Option<Decimal> = balance.available_minor.map(decimal_from_minor);
        let booked: Option<Decimal> = balance.booked_minor.map(decimal_from_minor);
        diesel::sql_query(
            "UPDATE banking_feed_accounts SET \
             available_balance = COALESCE($1, available_balance), \
             booked_balance = COALESCE($2, booked_balance), \
             currency = $3, balance_as_of = NOW(), updated_at = NOW() \
             WHERE connection_id = $4 AND org_id = $5 AND branch_id = $6 \
               AND provider_slug = $7 AND environment = $8 AND external_account_id = $9",
        )
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Numeric>, _>(available)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Numeric>, _>(booked)
        .bind::<diesel::sql_types::Text, _>(&balance.currency.to_ascii_uppercase())
        .bind::<diesel::sql_types::Uuid, _>(connection_id)
        .bind::<diesel::sql_types::Uuid, _>(scope.org_id)
        .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
        .bind::<diesel::sql_types::Text, _>(&balance.provider_slug)
        .bind::<diesel::sql_types::Text, _>(environment)
        .bind::<diesel::sql_types::Text, _>(&balance.source_account_id)
        .execute(conn)?;
        if let Some(account_balance) = booked.or(available) {
            diesel::sql_query(
                "UPDATE banking_accounts a SET balance = $1 \
                 FROM banking_feed_accounts f \
                 WHERE f.connection_id = $2 AND f.branch_id = $3 AND f.provider_slug = $4 \
                   AND f.environment = $5 AND f.external_account_id = $6 \
                   AND a.id = f.local_account_id AND a.branch_id = $3",
            )
            .bind::<diesel::sql_types::Numeric, _>(account_balance)
            .bind::<diesel::sql_types::Uuid, _>(connection_id)
            .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
            .bind::<diesel::sql_types::Text, _>(&balance.provider_slug)
            .bind::<diesel::sql_types::Text, _>(environment)
            .bind::<diesel::sql_types::Text, _>(&balance.source_account_id)
            .execute(conn)?;
        }
    }
    Ok(())
}
