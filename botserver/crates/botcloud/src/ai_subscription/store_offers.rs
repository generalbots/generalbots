use crate::ai_subscription::errors::{AiAuthorizationError, AiSubscriptionError};
use crate::ai_subscription::policy::{
    advertised_unlimited, normalize_currency, quote_total_micros, validate_credit_pack,
    validate_offer, MAX_UNITS,
};
use crate::ai_subscription::store_common::{decode_json, open_conn, JsonRow};
use crate::ai_subscription::types::{
    AiCreditPack, AiOfferRevision, AiQuote, CreateCreditPackRequest, CreateQuoteRequest,
    OfferDefinition, PublicAiOffer,
};
use chrono::Utc;
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Bool, Int4, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use uuid::Uuid;

const REVISION_JSON: &str = "jsonb_build_object(\
    'id', r.id, 'offer_id', r.offer_id, 'provider_org_id', o.provider_org_id, \
    'provider_branch_id', o.provider_branch_id, 'product_id', o.product_id, \
    'sku', o.sku, 'name', o.name, 'description', o.description, \
    'revision', r.revision, 'billable_unit', r.billable_unit, \
    'model_class', r.model_class, 'measure_input', r.measure_input, \
    'measure_output', r.measure_output, 'allowance_mode', r.allowance_mode, \
    'included_units', r.included_units, 'reset_period', r.reset_period, \
    'reset_timezone', r.reset_timezone, 'prepaid_pack_units', r.prepaid_pack_units, \
    'prepaid_pack_sku', r.prepaid_pack_sku, \
    'prepaid_pack_price_micros', r.prepaid_pack_price_micros, \
    'prepaid_expiry_days', r.prepaid_expiry_days, \
    'prepaid_expiry_policy', r.prepaid_expiry_policy, \
    'hard_cap_units', r.hard_cap_units, \
    'overage_opt_in_allowed', r.overage_opt_in_allowed, \
    'overage_rate_micros_per_unit', r.overage_rate_micros_per_unit, \
    'wholesale_cost_micros_per_unit', r.wholesale_cost_micros_per_unit, \
    'retail_price_micros_per_unit', r.retail_price_micros_per_unit, \
    'platform_fee_micros_per_unit', r.platform_fee_micros_per_unit, \
    'currency', r.currency, 'entitlement', r.entitlement, \
    'approved_at', r.approved_at) AS body";

pub(crate) fn load_revision_by_id(
    conn: &mut diesel::PgConnection,
    revision_id: Uuid,
) -> Result<AiOfferRevision, AiSubscriptionError> {
    let sql = format!(
        "SELECT {REVISION_JSON} FROM ai_offer_revisions r \
         JOIN ai_offers o ON o.id = r.offer_id WHERE r.id = $1"
    );
    let row: JsonRow = diesel::sql_query(&sql)
        .bind::<SqlUuid, _>(revision_id)
        .get_result::<JsonRow>(conn)
        .optional()?
        .ok_or(AiSubscriptionError::NotFound)?;
    decode_json(row.body, "offer_revision")
}

pub(crate) fn load_current_revision(
    conn: &mut diesel::PgConnection,
    offer_id: Uuid,
) -> Result<AiOfferRevision, AiSubscriptionError> {
    let sql = format!(
        "SELECT {REVISION_JSON} FROM ai_offer_revisions r \
         JOIN ai_offers o ON o.id = r.offer_id \
         WHERE o.id = $1 AND o.status = 'published' \
         ORDER BY r.revision DESC LIMIT 1"
    );
    let row: Option<JsonRow> = diesel::sql_query(&sql)
        .bind::<SqlUuid, _>(offer_id)
        .get_result::<JsonRow>(conn)
        .optional()?;
    match row {
        Some(row) => decode_json(row.body, "offer_revision"),
        None => Err(AiAuthorizationError::OfferNotPublished.into()),
    }
}

#[derive(QueryableByName)]
struct ExistingOfferRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    provider_branch_id: Uuid,
    #[diesel(sql_type = Int4)]
    current_revision: i32,
}

/// Publish an AI offer as provider-owned Product SKU metadata. The first call
/// creates revision 1; a later call creates an immutable next revision without
/// touching existing subscriptions, which keep their locked rate_revision_id.
pub fn publish_offer(
    pool: &botlib::db_pool::DbPool,
    def: &OfferDefinition,
) -> Result<AiOfferRevision, AiSubscriptionError> {
    validate_offer(def)?;
    let currency = normalize_currency(&def.currency)?;
    let timezone = def.reset_timezone.trim();
    let mut conn = open_conn(pool)?;
    conn.build_transaction().run::<_, AiSubscriptionError, _>(|conn| {
        let existing: Option<ExistingOfferRow> = diesel::sql_query(
            "SELECT id, provider_branch_id, current_revision FROM ai_offers \
             WHERE provider_org_id = $1 AND sku = $2 FOR UPDATE",
        )
        .bind::<SqlUuid, _>(def.provider_org_id)
        .bind::<Text, _>(&def.sku)
        .get_result::<ExistingOfferRow>(conn)
        .optional()?;
        let (offer_id, next_revision) = match existing {
            Some(row) => {
                if row.provider_branch_id != def.provider_branch_id {
                    return Err(AiAuthorizationError::SellerMismatch.into());
                }
                let next = row.current_revision.saturating_add(1);
                diesel::sql_query(
                    "UPDATE ai_offers SET name = $2, description = $3, product_id = $4, \
                     status = 'published', current_revision = $5, updated_at = NOW() \
                     WHERE id = $1",
                )
                .bind::<SqlUuid, _>(row.id)
                .bind::<Text, _>(&def.name)
                .bind::<Nullable<Text>, _>(def.description.as_deref())
                .bind::<Nullable<SqlUuid>, _>(def.product_id)
                .bind::<Int4, _>(next)
                .execute(conn)?;
                (row.id, next)
            }
            None => {
                let id = Uuid::new_v4();
                diesel::sql_query(
                    "INSERT INTO ai_offers \
                     (id, provider_org_id, provider_branch_id, product_id, sku, name, \
                      description, status, current_revision) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, 'published', 1)",
                )
                .bind::<SqlUuid, _>(id)
                .bind::<SqlUuid, _>(def.provider_org_id)
                .bind::<SqlUuid, _>(def.provider_branch_id)
                .bind::<Nullable<SqlUuid>, _>(def.product_id)
                .bind::<Text, _>(&def.sku)
                .bind::<Text, _>(&def.name)
                .bind::<Nullable<Text>, _>(def.description.as_deref())
                .execute(conn)?;
                (id, 1)
            }
        };
        let revision_id = Uuid::new_v4();
        diesel::sql_query(
            "INSERT INTO ai_offer_revisions \
             (id, offer_id, revision, billable_unit, model_class, measure_input, \
              measure_output, allowance_mode, included_units, reset_period, reset_timezone, \
              prepaid_pack_units, prepaid_pack_sku, prepaid_pack_price_micros, \
              prepaid_expiry_days, prepaid_expiry_policy, hard_cap_units, \
              overage_opt_in_allowed, overage_rate_micros_per_unit, \
              wholesale_cost_micros_per_unit, retail_price_micros_per_unit, \
              platform_fee_micros_per_unit, currency, entitlement) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21,$22,$23,$24)",
        )
        .bind::<SqlUuid, _>(revision_id)
        .bind::<SqlUuid, _>(offer_id)
        .bind::<Int4, _>(next_revision)
        .bind::<Text, _>(def.billable_unit.as_str())
        .bind::<Text, _>(&def.model_class)
        .bind::<Bool, _>(def.measure_input)
        .bind::<Bool, _>(def.measure_output)
        .bind::<Text, _>(def.allowance_mode.as_str())
        .bind::<Nullable<BigInt>, _>(def.included_units)
        .bind::<Text, _>(def.reset_period.as_str())
        .bind::<Text, _>(timezone)
        .bind::<Nullable<BigInt>, _>(def.prepaid_pack_units)
        .bind::<Nullable<Text>, _>(def.prepaid_pack_sku.as_deref())
        .bind::<Nullable<BigInt>, _>(def.prepaid_pack_price_micros)
        .bind::<Nullable<Int4>, _>(def.prepaid_expiry_days)
        .bind::<Text, _>(def.prepaid_expiry_policy.as_str())
        .bind::<Nullable<BigInt>, _>(def.hard_cap_units)
        .bind::<Bool, _>(def.overage_opt_in_allowed)
        .bind::<Nullable<BigInt>, _>(def.overage_rate_micros_per_unit)
        .bind::<BigInt, _>(def.wholesale_cost_micros_per_unit)
        .bind::<BigInt, _>(def.retail_price_micros_per_unit)
        .bind::<BigInt, _>(def.platform_fee_micros_per_unit)
        .bind::<Text, _>(&currency)
        .bind::<Text, _>(&def.entitlement)
        .execute(conn)?;
        load_revision_by_id(conn, revision_id)
    })
}

pub fn create_credit_pack(
    pool: &botlib::db_pool::DbPool,
    req: &CreateCreditPackRequest,
) -> Result<AiCreditPack, AiSubscriptionError> {
    let mut conn = open_conn(pool)?;
    conn.build_transaction().run::<_, AiSubscriptionError, _>(|conn| {
        let offer_currency: Option<String> = diesel::sql_query(
            "SELECT jsonb_build_object('currency', r.currency) AS body \
             FROM ai_offer_revisions r JOIN ai_offers o ON o.id = r.offer_id \
             WHERE o.id = $1 AND o.provider_org_id = $2 AND o.status = 'published' \
             ORDER BY r.revision DESC LIMIT 1",
        )
        .bind::<SqlUuid, _>(req.offer_id)
        .bind::<SqlUuid, _>(req.provider_org_id)
        .get_result::<JsonRow>(conn)
        .optional()?
        .and_then(|row| {
            row.body
                .get("currency")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string)
        });
        let offer_currency = offer_currency.ok_or(AiAuthorizationError::SellerMismatch)?;
        let pack = validate_credit_pack(req, &offer_currency)?;

        #[derive(QueryableByName)]
        struct PackKeyRow {
            #[diesel(sql_type = SqlUuid)]
            id: Uuid,
            #[diesel(sql_type = Int4)]
            revision: i32,
        }
        let existing: Option<PackKeyRow> = diesel::sql_query(
            "SELECT id, revision FROM ai_credit_packs \
             WHERE provider_org_id = $1 AND sku = $2 FOR UPDATE",
        )
        .bind::<SqlUuid, _>(req.provider_org_id)
        .bind::<Text, _>(&req.sku)
        .get_result::<PackKeyRow>(conn)
        .optional()?;
        let (id, revision) = match existing {
            Some(row) => {
                let next = row.revision.saturating_add(1);
                diesel::sql_query(
                    "UPDATE ai_credit_packs SET offer_id = $2, name = $3, units = $4, \
                     price_micros = $5, currency = $6, expiry_days = $7, expiry_policy = $8, \
                     status = 'published', revision = $9, updated_at = NOW() WHERE id = $1",
                )
                .bind::<SqlUuid, _>(row.id)
                .bind::<SqlUuid, _>(pack.offer_id)
                .bind::<Text, _>(&pack.name)
                .bind::<BigInt, _>(pack.units)
                .bind::<BigInt, _>(pack.price_micros)
                .bind::<Text, _>(&pack.currency)
                .bind::<Nullable<Int4>, _>(pack.expiry_days)
                .bind::<Text, _>(pack.expiry_policy.as_str())
                .bind::<Int4, _>(next)
                .execute(conn)?;
                (row.id, next)
            }
            None => {
                let id = Uuid::new_v4();
                diesel::sql_query(
                    "INSERT INTO ai_credit_packs \
                     (id, offer_id, provider_org_id, sku, name, units, price_micros, currency, \
                      expiry_days, expiry_policy, status, revision) \
                     VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,'published',1)",
                )
                .bind::<SqlUuid, _>(id)
                .bind::<SqlUuid, _>(pack.offer_id)
                .bind::<SqlUuid, _>(pack.provider_org_id)
                .bind::<Text, _>(&pack.sku)
                .bind::<Text, _>(&pack.name)
                .bind::<BigInt, _>(pack.units)
                .bind::<BigInt, _>(pack.price_micros)
                .bind::<Text, _>(&pack.currency)
                .bind::<Nullable<Int4>, _>(pack.expiry_days)
                .bind::<Text, _>(pack.expiry_policy.as_str())
                .execute(conn)?;
                (id, 1)
            }
        };
        Ok(AiCreditPack {
            id,
            offer_id: pack.offer_id,
            provider_org_id: pack.provider_org_id,
            sku: pack.sku,
            name: pack.name,
            units: pack.units,
            price_micros: pack.price_micros,
            currency: pack.currency,
            expiry_days: pack.expiry_days,
            expiry_policy: pack.expiry_policy,
            revision,
        })
    })
}

pub fn offer_provider_branch(
    pool: &botlib::db_pool::DbPool,
    offer_id: Uuid,
    provider_org_id: Uuid,
) -> Result<Uuid, AiSubscriptionError> {
    let mut conn = open_conn(pool)?;
    let row: Option<JsonRow> = diesel::sql_query(
        "SELECT jsonb_build_object('provider_branch_id', provider_branch_id) AS body \
         FROM ai_offers WHERE id = $1 AND provider_org_id = $2 AND status = 'published'",
    )
    .bind::<SqlUuid, _>(offer_id)
    .bind::<SqlUuid, _>(provider_org_id)
    .get_result::<JsonRow>(&mut conn)
    .optional()?;
    let row = row.ok_or(AiAuthorizationError::SellerMismatch)?;
    row.body
        .get("provider_branch_id")
        .and_then(serde_json::Value::as_str)
        .and_then(|value| Uuid::parse_str(value).ok())
        .ok_or(AiSubscriptionError::Storage("offer_provider_branch"))
}

pub(crate) fn load_credit_pack(
    conn: &mut diesel::PgConnection,
    pack_id: Uuid,
) -> Result<AiCreditPack, AiSubscriptionError> {
    let row: JsonRow = diesel::sql_query(
        "SELECT jsonb_build_object(\
         'id', id, 'offer_id', offer_id, 'provider_org_id', provider_org_id, \
         'sku', sku, 'name', name, 'units', units, 'price_micros', price_micros, \
         'currency', currency, 'expiry_days', expiry_days, \
         'expiry_policy', expiry_policy, 'revision', revision) AS body \
         FROM ai_credit_packs WHERE id = $1 AND status = 'published'",
    )
    .bind::<SqlUuid, _>(pack_id)
    .get_result::<JsonRow>(conn)
    .optional()?
    .ok_or(AiSubscriptionError::NotFound)?;
    decode_json(row.body, "credit_pack")
}

pub fn list_public_offers(
    pool: &botlib::db_pool::DbPool,
) -> Result<Vec<PublicAiOffer>, AiSubscriptionError> {
    let mut conn = open_conn(pool)?;
    let rows = diesel::sql_query(
        "SELECT jsonb_build_object('id', id) AS body FROM ai_offers \
         WHERE status = 'published' ORDER BY provider_org_id, sku",
    )
    .load::<JsonRow>(&mut conn)?;
    let mut offers = Vec::with_capacity(rows.len());
    for row in rows {
        let Some(offer_id) = row
            .body
            .get("id")
            .and_then(serde_json::Value::as_str)
            .and_then(|value| Uuid::parse_str(value).ok())
        else {
            continue;
        };
        let revision = load_current_revision(&mut conn, offer_id)?;
        let unlimited = advertised_unlimited(revision.allowance_mode, revision.hard_cap_units);
        offers.push(PublicAiOffer {
            offer_id: revision.offer_id,
            offer_revision_id: revision.id,
            provider_org_id: revision.provider_org_id,
            sku: revision.sku,
            name: revision.name,
            description: revision.description,
            billable_unit: revision.billable_unit,
            model_class: revision.model_class,
            measure_input: revision.measure_input,
            measure_output: revision.measure_output,
            allowance_mode: revision.allowance_mode,
            included_units: revision.included_units,
            reset_period: revision.reset_period,
            reset_timezone: revision.reset_timezone,
            prepaid_pack_units: revision.prepaid_pack_units,
            prepaid_pack_sku: revision.prepaid_pack_sku,
            prepaid_pack_price_micros: revision.prepaid_pack_price_micros,
            prepaid_expiry_policy: revision.prepaid_expiry_policy,
            hard_cap_units: revision.hard_cap_units,
            overage_opt_in_allowed: revision.overage_opt_in_allowed,
            overage_rate_micros_per_unit: revision.overage_rate_micros_per_unit,
            retail_price_micros_per_unit: revision.retail_price_micros_per_unit,
            platform_fee_micros_per_unit: revision.platform_fee_micros_per_unit,
            currency: revision.currency,
            entitlement: revision.entitlement,
            advertised_unlimited: unlimited,
        });
    }
    Ok(offers)
}

pub fn create_quote(
    pool: &botlib::db_pool::DbPool,
    req: &CreateQuoteRequest,
) -> Result<AiQuote, AiSubscriptionError> {
    if req.quantity <= 0 || req.quantity > MAX_UNITS {
        return Err(AiSubscriptionError::Validation(
            "quote quantity must be positive and bounded",
        ));
    }
    let mut conn = open_conn(pool)?;
    conn.build_transaction().run::<_, AiSubscriptionError, _>(|conn| {
        let revision = load_current_revision(conn, req.offer_id)?;
        let total_micros =
            quote_total_micros(req.quantity, revision.retail_price_micros_per_unit)?;
        let unlimited = advertised_unlimited(revision.allowance_mode, revision.hard_cap_units);
        let id = Uuid::new_v4();
        let created_at = Utc::now();
        diesel::sql_query(
            "INSERT INTO ai_quotes \
             (id, offer_id, offer_revision_id, provider_org_id, customer_org_id, \
              billable_unit, model_class, allowance_mode, included_units, reset_period, \
              reset_timezone, prepaid_pack_units, prepaid_pack_sku, prepaid_expiry_policy, \
              hard_cap_units, overage_opt_in_allowed, overage_rate_micros_per_unit, \
              wholesale_cost_micros_per_unit, retail_price_micros_per_unit, \
              platform_fee_micros_per_unit, currency, entitlement, quantity, total_micros, \
              advertised_unlimited, created_at) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21,$22,$23,$24,$25,$26)",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(revision.offer_id)
        .bind::<SqlUuid, _>(revision.id)
        .bind::<SqlUuid, _>(revision.provider_org_id)
        .bind::<Nullable<SqlUuid>, _>(req.customer_org_id)
        .bind::<Text, _>(revision.billable_unit.as_str())
        .bind::<Text, _>(&revision.model_class)
        .bind::<Text, _>(revision.allowance_mode.as_str())
        .bind::<Nullable<BigInt>, _>(revision.included_units)
        .bind::<Text, _>(revision.reset_period.as_str())
        .bind::<Text, _>(&revision.reset_timezone)
        .bind::<Nullable<BigInt>, _>(revision.prepaid_pack_units)
        .bind::<Nullable<Text>, _>(revision.prepaid_pack_sku.as_deref())
        .bind::<Text, _>(revision.prepaid_expiry_policy.as_str())
        .bind::<Nullable<BigInt>, _>(revision.hard_cap_units)
        .bind::<Bool, _>(revision.overage_opt_in_allowed)
        .bind::<Nullable<BigInt>, _>(revision.overage_rate_micros_per_unit)
        .bind::<BigInt, _>(revision.wholesale_cost_micros_per_unit)
        .bind::<BigInt, _>(revision.retail_price_micros_per_unit)
        .bind::<BigInt, _>(revision.platform_fee_micros_per_unit)
        .bind::<Text, _>(&revision.currency)
        .bind::<Text, _>(&revision.entitlement)
        .bind::<BigInt, _>(req.quantity)
        .bind::<BigInt, _>(total_micros)
        .bind::<Bool, _>(unlimited)
        .bind::<Timestamptz, _>(created_at)
        .execute(conn)?;
        Ok(AiQuote {
            id,
            offer_id: revision.offer_id,
            offer_revision_id: revision.id,
            provider_org_id: revision.provider_org_id,
            customer_org_id: req.customer_org_id,
            billable_unit: revision.billable_unit,
            model_class: revision.model_class,
            allowance_mode: revision.allowance_mode,
            included_units: revision.included_units,
            reset_period: revision.reset_period,
            reset_timezone: revision.reset_timezone,
            prepaid_pack_units: revision.prepaid_pack_units,
            prepaid_pack_sku: revision.prepaid_pack_sku,
            prepaid_expiry_policy: revision.prepaid_expiry_policy,
            hard_cap_units: revision.hard_cap_units,
            overage_opt_in_allowed: revision.overage_opt_in_allowed,
            overage_rate_micros_per_unit: revision.overage_rate_micros_per_unit,
            wholesale_cost_micros_per_unit: revision.wholesale_cost_micros_per_unit,
            retail_price_micros_per_unit: revision.retail_price_micros_per_unit,
            platform_fee_micros_per_unit: revision.platform_fee_micros_per_unit,
            currency: revision.currency,
            entitlement: revision.entitlement,
            quantity: req.quantity,
            total_micros,
            advertised_unlimited: unlimited,
            created_at,
        })
    })
}
/// Provider Products view: current revisions of every AI offer owned by a
/// seller organization, including internal cost fields for authorized staff.
pub fn list_ai_offers_for_provider(
    pool: &botlib::db_pool::DbPool,
    provider_org_id: Uuid,
) -> Result<Vec<AiOfferRevision>, AiSubscriptionError> {
    if provider_org_id.is_nil() {
        return Err(AiSubscriptionError::Validation(
            "provider_org_id is required",
        ));
    }
    let mut conn = open_conn(pool)?;
    let sql = format!(
        "SELECT {REVISION_JSON} FROM ai_offer_revisions r \
         JOIN ai_offers o ON o.id = r.offer_id \
         WHERE o.provider_org_id = $1 AND r.revision = o.current_revision \
         ORDER BY o.sku ASC"
    );
    let rows = diesel::sql_query(&sql)
        .bind::<SqlUuid, _>(provider_org_id)
        .load::<JsonRow>(&mut conn)?;
    let mut offers = Vec::with_capacity(rows.len());
    for row in rows {
        offers.push(decode_json(row.body, "offer_revision")?);
    }
    Ok(offers)
}

/// Provider Products view: published prepaid AI credit packs owned by a seller.
pub fn list_credit_packs_for_provider(
    pool: &botlib::db_pool::DbPool,
    provider_org_id: Uuid,
) -> Result<Vec<AiCreditPack>, AiSubscriptionError> {
    if provider_org_id.is_nil() {
        return Err(AiSubscriptionError::Validation(
            "provider_org_id is required",
        ));
    }
    let mut conn = open_conn(pool)?;
    let rows = diesel::sql_query(
        "SELECT jsonb_build_object(\
         'id', id, 'offer_id', offer_id, 'provider_org_id', provider_org_id, \
         'sku', sku, 'name', name, 'units', units, 'price_micros', price_micros, \
         'currency', currency, 'expiry_days', expiry_days, \
         'expiry_policy', expiry_policy, 'revision', revision) AS body \
         FROM ai_credit_packs \
         WHERE provider_org_id = $1 AND status = 'published' \
         ORDER BY sku ASC",
    )
    .bind::<SqlUuid, _>(provider_org_id)
    .load::<JsonRow>(&mut conn)?;
    let mut packs = Vec::with_capacity(rows.len());
    for row in rows {
        packs.push(decode_json(row.body, "credit_pack")?);
    }
    Ok(packs)
}
