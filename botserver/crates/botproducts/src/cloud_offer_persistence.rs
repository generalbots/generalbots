//! PostgreSQL owns the seller's drafts and immutable publication history.
//! Lock a single seller for writes, including the first concurrent draft.
use super::*;
use crate::cloud_offers_api::OfferApiError;
use diesel::prelude::*;
use diesel::sql_types::{Jsonb, Uuid as SqlUuid};

#[derive(QueryableByName)]
struct Snapshot {
    #[diesel(sql_type = SqlUuid)]
    seller_branch_id: Uuid,
    #[diesel(sql_type = Jsonb)]
    payload: serde_json::Value,
}

fn unavailable() -> OfferApiError {
    (
        axum::http::StatusCode::SERVICE_UNAVAILABLE,
        axum::Json(serde_json::json!({
            "code":"offer_store_unavailable", "error":"Offer store unavailable"
        })),
    )
}

fn decode(snapshot: Snapshot) -> Result<CloudOfferStore, OfferApiError> {
    let mut store: CloudOfferStore =
        serde_json::from_value(snapshot.payload).map_err(|_| unavailable())?;
    for (id, record) in &store.offers {
        if record.seller_branch_id != snapshot.seller_branch_id || record.offer_id != *id {
            return Err(unavailable());
        }
        let key = (
            record.seller_branch_id,
            normalized_code(&record.draft.offer_code),
        );
        if store.by_seller_code.insert(key, *id).is_some() {
            return Err(unavailable());
        }
    }
    for (id, revisions) in &store.revisions {
        if !store.offers.contains_key(id)
            || revisions
                .iter()
                .any(|r| r.seller_branch_id != snapshot.seller_branch_id || r.offer_id != *id)
        {
            return Err(unavailable());
        }
    }
    Ok(store)
}

pub fn load_seller(
    conn: &mut PgConnection,
    seller: Uuid,
) -> Result<CloudOfferStore, OfferApiError> {
    diesel::sql_query(
        "SELECT seller_branch_id, payload FROM product_offer_snapshots WHERE seller_branch_id = $1",
    )
    .bind::<SqlUuid, _>(seller)
    .get_result::<Snapshot>(conn)
    .optional()
    .map_err(|_| unavailable())?
    .map(decode)
    .transpose()
    .map(Option::unwrap_or_default)
}

pub fn public_offers(
    conn: &mut PgConnection,
    now: DateTime<Utc>,
) -> Result<Vec<(Uuid, PublicOffer)>, OfferApiError> {
    let rows = diesel::sql_query(
        "SELECT s.seller_branch_id, s.payload FROM product_offer_snapshots s
        JOIN branches b ON b.id = s.seller_branch_id WHERE b.is_active ORDER BY s.seller_branch_id",
    )
    .load::<Snapshot>(conn)
    .map_err(|_| unavailable())?;
    let mut offers = Vec::new();
    for row in rows {
        let seller = row.seller_branch_id;
        offers.extend(
            decode(row)?
                .public_projection(seller, now)
                .into_iter()
                .map(|v| (seller, v)),
        );
    }
    Ok(offers)
}

struct WriteFailure(OfferApiError);
impl From<diesel::result::Error> for WriteFailure {
    fn from(_: diesel::result::Error) -> Self {
        Self(unavailable())
    }
}

pub(crate) fn update_seller<T>(
    conn: &mut PgConnection,
    seller: Uuid,
    apply: impl FnOnce(&mut PgConnection, &mut CloudOfferStore) -> Result<T, OfferApiError>,
) -> Result<T, OfferApiError> {
    conn.transaction::<_, WriteFailure, _>(|conn| {
        diesel::sql_query(
            "INSERT INTO product_offer_snapshots (seller_branch_id, payload)
            VALUES ($1, $2) ON CONFLICT (seller_branch_id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(seller)
        .bind::<Jsonb, _>(
            serde_json::to_value(CloudOfferStore::new())
                .map_err(|_| WriteFailure(unavailable()))?,
        )
        .execute(conn)?;
        let row = diesel::sql_query(
            "SELECT seller_branch_id, payload FROM product_offer_snapshots
            WHERE seller_branch_id = $1 FOR UPDATE",
        )
        .bind::<SqlUuid, _>(seller)
        .get_result::<Snapshot>(conn)?;
        let mut store = decode(row).map_err(WriteFailure)?;
        let result = apply(conn, &mut store).map_err(WriteFailure)?;
        let payload = serde_json::to_value(store).map_err(|_| WriteFailure(unavailable()))?;
        diesel::sql_query(
            "UPDATE product_offer_snapshots SET payload = $2, updated_at = now()
            WHERE seller_branch_id = $1",
        )
        .bind::<SqlUuid, _>(seller)
        .bind::<Jsonb, _>(payload)
        .execute(conn)?;
        Ok(result)
    })
    .map_err(|err| err.0)
}

#[cfg(test)]
pub(super) fn restore_for_test(
    seller_branch_id: Uuid,
    payload: serde_json::Value,
) -> Result<CloudOfferStore, OfferApiError> {
    decode(Snapshot {
        seller_branch_id,
        payload,
    })
}
