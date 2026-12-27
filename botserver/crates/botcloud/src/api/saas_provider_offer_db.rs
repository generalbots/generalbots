//! Read/sync helpers for provider offers used by the provider admin API (#4224).

use super::*;

use crate::saas_provider_policy::OfferReadinessInput;

#[derive(QueryableByName)]
struct OfferSnapshotRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    provider_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    slug: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    display_name: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    price_cents: i64,
    #[diesel(sql_type = diesel::sql_types::Text)]
    currency: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    delivery_host: Option<String>,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    revision: i64,
}

/// Loads every offer in the installation so provider readiness can be
/// projected from actual published offer rows.
pub(crate) fn load_provider_offers(
    conn: &mut diesel::PgConnection,
    installation_id: Uuid,
) -> Result<Vec<OfferReadinessInput>, (StatusCode, String)> {
    diesel::sql_query(
        "SELECT id, provider_id, slug, display_name, status, price_cents, \
                currency, delivery_host, revision \
           FROM saas_provider_offers \
          WHERE installation_id = $1 ORDER BY provider_id, created_at, id",
    )
    .bind::<diesel::sql_types::Uuid, _>(installation_id)
    .load::<OfferSnapshotRow>(conn)
    .map_err(|e| super::saas_provider_db::internal_error("Provider offers query", e))
    .map(|rows| {
        rows.into_iter()
            .map(|row| OfferReadinessInput {
                id: row.id,
                provider_id: row.provider_id,
                slug: row.slug,
                display_name: row.display_name,
                status: row.status,
                price_cents: row.price_cents,
                currency: row.currency,
                delivery_host: row.delivery_host,
                revision: row.revision,
            })
            .collect()
    })
}

/// Keeps the legacy denormalized provider flag aligned with the real offers
/// table without bumping the provider edit revision.
pub(crate) fn sync_provider_offers_published(
    conn: &mut diesel::PgConnection,
    installation_id: Uuid,
    provider_id: Uuid,
) -> Result<(), (StatusCode, String)> {
    diesel::sql_query(
        "UPDATE saas_providers SET offers_published = EXISTS (\
            SELECT 1 FROM saas_provider_offers \
             WHERE installation_id = $1 AND provider_id = $2 AND status = 'published'\
         ), updated_at = NOW() \
         WHERE installation_id = $1 AND id = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(installation_id)
    .bind::<diesel::sql_types::Uuid, _>(provider_id)
    .execute(conn)
    .map_err(|e| super::saas_provider_db::internal_error("Provider offers flag sync", e))?;
    Ok(())
}
