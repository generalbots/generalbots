//! One versioned catalog per seller. Compare-and-swap covers draft edits,
//! source refreshes, publication and retirement across gateway processes.
use super::{normalized_code, CloudOfferStore, OfferLifecycleState, PublicOffer};
use botbilling::commerce::OfferAvailability;
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Jsonb, Uuid as SqlUuid};
use uuid::Uuid;

#[derive(QueryableByName)]
struct Catalog {
    #[diesel(sql_type = SqlUuid)]
    seller_branch_id: Uuid,
    #[diesel(sql_type = BigInt)]
    generation: i64,
    #[diesel(sql_type = Jsonb)]
    payload: serde_json::Value,
}

impl Catalog {
    fn decode(self) -> QueryResult<CloudOfferStore> {
        let mut catalog: CloudOfferStore = serde_json::from_value(self.payload)
            .map_err(|e| diesel::result::Error::DeserializationError(Box::new(e)))?;
        let seller = self.seller_branch_id;
        let invalid =
            || diesel::result::Error::DeserializationError("invalid seller catalog".into());
        for (id, record) in &catalog.offers {
            if record.seller_branch_id != seller || *id != record.offer_id {
                return Err(invalid());
            }
            let key = (seller, normalized_code(&record.draft.offer_code));
            if catalog.by_seller_code.insert(key, *id).is_some() {
                return Err(invalid());
            }
        }
        for (id, history) in &catalog.revisions {
            if !catalog.offers.contains_key(id)
                || history
                    .iter()
                    .any(|r| r.seller_branch_id != seller || r.offer_id != *id)
            {
                return Err(invalid());
            }
        }
        catalog.generation = self.generation;
        Ok(catalog)
    }
}

fn public_revisions_with_identity(
    store: &CloudOfferStore,
    seller: Uuid,
    now: DateTime<Utc>,
) -> Vec<(Uuid, PublicOffer)> {
    let mut offers: Vec<(Uuid, PublicOffer)> = store
        .offers_for_seller(seller)
        .into_iter()
        .filter(|record| {
            record.state == OfferLifecycleState::Published && record.current_revision > 0
        })
        .filter_map(|record| {
            let revision = store.revision_for_offer(
                seller,
                record.offer_id,
                record.current_revision,
            )?;
            if revision.customer_group.is_some() {
                return None;
            }
            let offer = PublicOffer::from_revision(revision, now).ok()?;
            if offer.availability != OfferAvailability::Available {
                return None;
            }
            Some((record.offer_id, offer))
        })
        .collect();
    offers.sort_by(|a, b| {
        a.1.offer_code
            .cmp(&b.1.offer_code)
            .then_with(|| a.1.revision.cmp(&b.1.revision))
            .then_with(|| a.0.cmp(&b.0))
    });
    offers
}

impl CloudOfferStore {
    pub fn load_seller(conn: &mut PgConnection, seller: Uuid) -> QueryResult<Self> {
        diesel::sql_query(
            "SELECT seller_branch_id, generation, payload FROM products_cloud_catalogs
             WHERE seller_branch_id = $1",
        )
        .bind::<SqlUuid, _>(seller)
        .get_result::<Catalog>(conn)
        .optional()?
        .map(Catalog::decode)
        .transpose()
        .map(Option::unwrap_or_default)
    }

    /// Published, public, currently available revisions for one seller with
    /// their immutable offer identity and public projection. Every commercial
    /// reader (public offers, storefront, quote resolution and provider
    /// workspace) uses this same revision source.
    pub fn published_offers_for_seller(
        conn: &mut PgConnection,
        seller: Uuid,
        now: DateTime<Utc>,
    ) -> QueryResult<Vec<(Uuid, PublicOffer)>> {
        let row = diesel::sql_query(
            "SELECT c.seller_branch_id, c.generation, c.payload FROM products_cloud_catalogs c
             JOIN branches b ON b.id = c.seller_branch_id AND b.is_active
             WHERE c.seller_branch_id = $1",
        )
        .bind::<SqlUuid, _>(seller)
        .get_result::<Catalog>(conn)
        .optional()?;
        let Some(row) = row else {
            return Ok(Vec::new());
        };
        let store = row.decode()?;
        Ok(public_revisions_with_identity(&store, seller, now))
    }

    /// Published, public, currently available revisions across all active
    /// sellers, paired with both the selling branch and immutable offer id.
    pub fn published_catalog_offers(
        conn: &mut PgConnection,
        now: DateTime<Utc>,
    ) -> QueryResult<Vec<(Uuid, Uuid, PublicOffer)>> {
        let rows = diesel::sql_query(
            "SELECT c.seller_branch_id, c.generation, c.payload FROM products_cloud_catalogs c
             JOIN branches b ON b.id = c.seller_branch_id AND b.is_active
             ORDER BY c.seller_branch_id",
        )
        .load::<Catalog>(conn)?;
        let mut published = Vec::new();
        for row in rows {
            let seller = row.seller_branch_id;
            let store = row.decode()?;
            published.extend(
                public_revisions_with_identity(&store, seller, now)
                    .into_iter()
                    .map(|(offer_id, offer)| (seller, offer_id, offer)),
            );
        }
        Ok(published)
    }

    pub fn published_catalog(
        conn: &mut PgConnection,
        now: DateTime<Utc>,
    ) -> QueryResult<Vec<(Uuid, PublicOffer)>> {
        let rows = diesel::sql_query(
            "SELECT c.seller_branch_id, c.generation, c.payload FROM products_cloud_catalogs c
             JOIN branches b ON b.id = c.seller_branch_id AND b.is_active
             ORDER BY c.seller_branch_id",
        )
        .load::<Catalog>(conn)?;
        let mut published = Vec::new();
        for row in rows {
            let seller = row.seller_branch_id;
            let store = row.decode()?;
            published.extend(
                public_revisions_with_identity(&store, seller, now)
                    .into_iter()
                    .map(|(_, offer)| (seller, offer)),
            );
        }
        Ok(published)
    }

    pub(crate) fn save_seller(
        &mut self,
        conn: &mut PgConnection,
        seller: Uuid,
    ) -> QueryResult<bool> {
        if self
            .offers
            .values()
            .any(|record| record.seller_branch_id != seller)
        {
            return Err(diesel::result::Error::SerializationError(
                "seller mismatch".into(),
            ));
        }
        let payload = serde_json::to_value(&*self)
            .map_err(|e| diesel::result::Error::SerializationError(Box::new(e)))?;
        let written = if self.generation == 0 {
            diesel::sql_query(
                "INSERT INTO products_cloud_catalogs (seller_branch_id, generation, payload)
                 VALUES ($1, 1, $2) ON CONFLICT (seller_branch_id) DO NOTHING",
            )
            .bind::<SqlUuid, _>(seller)
            .bind::<Jsonb, _>(payload)
            .execute(conn)?
        } else {
            diesel::sql_query(
                "UPDATE products_cloud_catalogs SET generation = generation + 1, payload = $2
                 WHERE seller_branch_id = $1 AND generation = $3",
            )
            .bind::<SqlUuid, _>(seller)
            .bind::<Jsonb, _>(payload)
            .bind::<BigInt, _>(self.generation)
            .execute(conn)?
        };
        if written == 1 {
            self.generation += 1;
        }
        Ok(written == 1)
    }
}

#[cfg(test)]
#[test]
fn public_revisions_keep_offer_identity_and_exclude_private_or_draft_offers() {
    use super::cloud_offers_tests::{now, publish};
    let seller = Uuid::new_v4();
    let mut store = CloudOfferStore::new();
    let public_id = publish(&mut store, seller, "standard", "USD", "3.99", None);
    let private_id = publish(&mut store, seller, "vip", "USD", "2.49", Some("vip"));
    let draft_id = store
        .create_draft(
            seller,
            botbilling::commerce::CloudOfferDraft {
                offer_code: "draft".into(),
                public_name: "Draft".into(),
                public_benefits: vec![],
                sku: "shared".into(),
                product_id: Uuid::from_bytes(seller.into_bytes()),
                price_list_id: Uuid::from_bytes([2; 16]),
                price_list_item_id: Uuid::from_bytes([3; 16]),
                entitlement_plan: "draft".into(),
                period: botbilling::commerce::BillingPeriod::Monthly,
                currency: "USD".into(),
                effective_from: now() - chrono::Duration::days(10),
                effective_until: Some(now() + chrono::Duration::days(300)),
                trial: botbilling::commerce::TrialPolicy::default(),
                included_allowances: vec![],
                allowed_addons: vec![],
                fulfillment_mode: botbilling::commerce::FulfillmentMode::Provisioned,
                tax_basis: "exclusive".into(),
            },
            botbilling::commerce::OfferSourceSnapshot {
                product_id: Uuid::from_bytes(seller.into_bytes()),
                product_branch_id: seller,
                product_active: true,
                product_sku: "shared".into(),
                tax_rate: bigdecimal::BigDecimal::from(0),
                price_list_id: Uuid::from_bytes([2; 16]),
                price_list_branch_id: seller,
                price_list_active: true,
                price_list_currency: "USD".into(),
                price_list_customer_group: None,
                price_list_priority: 0,
                price_list_valid_from: Some((now() - chrono::Duration::days(10)).date_naive()),
                price_list_valid_until: Some((now() + chrono::Duration::days(300)).date_naive()),
                price_list_item_id: Uuid::from_bytes([3; 16]),
                price_list_item_list_id: Uuid::from_bytes([2; 16]),
                price_list_item_product_id: Some(Uuid::from_bytes(seller.into_bytes())),
                unit_price: bigdecimal::BigDecimal::from(1),
                min_quantity: 1,
            },
            now(),
        )
        .expect("draft created");
    let published = public_revisions_with_identity(&store, seller, now());
    assert_eq!(published.len(), 1);
    assert_eq!(published[0].0, public_id);
    assert_eq!(published[0].1.offer_code, "standard");
    assert_eq!(published[0].1.unit_amount_minor, 399);
    assert_ne!(published[0].0, private_id);
    assert_ne!(published[0].0, draft_id);
    assert!(store.public_projection(seller, now()).len() == 1);
    store.retire(seller, public_id, 1, now()).expect("retire");
    assert!(public_revisions_with_identity(&store, seller, now()).is_empty());
}

#[cfg(test)]
#[test]
#[ignore = "requires PRODUCTS_TEST_DATABASE_URL with the Products migration"]
fn catalog_reloads_history_and_rejects_stale_writers() {
    use super::cloud_offers_tests::{now, publish};
    use diesel::connection::SimpleConnection;
    let url = std::env::var("PRODUCTS_TEST_DATABASE_URL").expect("local test URL");
    let mut db = PgConnection::establish(&url).expect("connect");
    db.batch_execute(
        "SET search_path TO pg_temp;
        CREATE TEMP TABLE products_cloud_catalogs
            (LIKE public.products_cloud_catalogs INCLUDING ALL);
        CREATE TEMP TABLE branches(id uuid PRIMARY KEY, is_active boolean);",
    )
    .expect("isolated tables");
    let seller = Uuid::new_v4();
    diesel::sql_query("INSERT INTO branches VALUES ($1, true)")
        .bind::<SqlUuid, _>(seller)
        .execute(&mut db)
        .expect("branch");
    let mut first = CloudOfferStore::load_seller(&mut db, seller).unwrap();
    let mut stale = CloudOfferStore::load_seller(&mut db, seller).unwrap();
    let id = publish(&mut first, seller, "standard", "USD", "3.99", None);
    assert!(first.save_seller(&mut db, seller).unwrap());
    assert!(!stale.save_seller(&mut db, seller).unwrap());
    let mut restored = CloudOfferStore::load_seller(&mut db, seller).unwrap();
    assert_eq!(restored.record(id), first.record(id));
    assert_eq!(restored.by_seller_code, first.by_seller_code);
    assert_eq!(
        CloudOfferStore::published_catalog(&mut db, now()).unwrap()[0]
            .1
            .unit_amount_minor,
        399
    );
    let other = Uuid::new_v4();
    assert!(CloudOfferStore::load_seller(&mut db, other)
        .unwrap()
        .record(id)
        .is_none());
    assert!(restored.save_seller(&mut db, other).is_err());
    restored.retire(seller, id, 1, now()).unwrap();
    assert!(restored.save_seller(&mut db, seller).unwrap());
    assert!(!first.save_seller(&mut db, seller).unwrap());
    assert!(CloudOfferStore::published_catalog(&mut db, now())
        .unwrap()
        .is_empty());
    let history = CloudOfferStore::load_seller(&mut db, seller).unwrap();
    assert!(history.revision_for_offer(seller, id, 1).is_some());
}

#[cfg(test)]
pub(super) fn restore_for_test(
    seller_branch_id: Uuid,
    payload: serde_json::Value,
) -> QueryResult<CloudOfferStore> {
    Catalog { seller_branch_id, generation: 1, payload }.decode()
}
