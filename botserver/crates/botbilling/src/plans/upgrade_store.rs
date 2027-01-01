//! Durable PostgreSQL storage for Standard upgrade quotes, activation
//! evidence and idempotency receipts (#4235).
//!
//! The quote row is the single source of truth for price, term, currency,
//! seller/offer revision and expiry. Published offers remain the pricing
//! authority: the quote is checked against the seller's persisted
//! `products_cloud_catalogs` revision before it can mutate a subscription.

use super::upgrade::*;
use crate::commerce::{
    normalize_currency, to_minor_units, BillingPeriod as CommercePeriod, QuoteSnapshot, QuoteStatus,
};
use crate::schema::billing_subscription_quotes;
use crate::BillingPeriod;
use bigdecimal::BigDecimal;
use chrono::{DateTime, NaiveDate, Utc};
use diesel::prelude::*;
use diesel::sql_types::{
    BigInt, Int4, Jsonb, Nullable, Text, Timestamptz, Uuid as SqlUuid,
};
use serde_json::Value;
use std::str::FromStr;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DurableUpgradeQuote {
    pub quote_id: Uuid,
    pub quote_revision: u32,
    pub customer_account_branch_id: Uuid,
    pub customer_account_org_id: Uuid,
    pub seller_branch_id: Uuid,
    pub offer_id: Uuid,
    pub offer_revision: u64,
    pub offer_code: String,
    pub sku: String,
    pub entitlement_plan: String,
    pub term: BillingPeriod,
    pub quantity: i64,
    pub currency: String,
    pub unit_amount_minor: i64,
    pub subtotal_minor: i64,
    pub discount_minor: i64,
    pub tax_minor: i64,
    pub total_minor: i64,
    pub due_now_minor: i64,
    pub recurring_amount_minor: i64,
    pub trial_days: u32,
    pub terms_version: String,
    pub status: String,
    pub issued_at: DateTime<Utc>,
    pub valid_until: DateTime<Utc>,
    pub accepted_at: Option<DateTime<Utc>>,
    pub idempotency_key: Option<String>,
}

#[derive(Debug, Clone, Queryable)]
#[diesel(table_name = billing_subscription_quotes)]
struct QuoteRow {
    id: Uuid,
    quote_revision: i32,
    customer_account_branch_id: Uuid,
    customer_account_org_id: Uuid,
    seller_branch_id: Uuid,
    offer_id: Uuid,
    offer_revision: i64,
    offer_code: String,
    sku: String,
    entitlement_plan: String,
    period: String,
    quantity: i64,
    currency: String,
    unit_amount_minor: i64,
    subtotal_minor: i64,
    discount_minor: i64,
    tax_minor: i64,
    total_minor: i64,
    due_now_minor: i64,
    recurring_amount_minor: i64,
    trial_days: i32,
    terms_version: String,
    status: String,
    issued_at: DateTime<Utc>,
    valid_until: DateTime<Utc>,
    accepted_at: Option<DateTime<Utc>>,
    idempotency_key: Option<String>,
    #[allow(dead_code)]
    payload: Value,
    #[allow(dead_code)]
    created_at: DateTime<Utc>,
    #[allow(dead_code)]
    updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, QueryableByName)]
struct EvidenceRow {
    #[diesel(sql_type = Text)]
    kind: String,
    #[diesel(sql_type = Text)]
    reference: String,
    #[diesel(sql_type = BigInt)]
    amount_minor: i64,
    #[diesel(sql_type = Nullable<Text>)]
    currency: Option<String>,
    #[diesel(sql_type = Nullable<Int4>)]
    trial_days: Option<i32>,
    #[diesel(sql_type = Timestamptz)]
    recorded_at: DateTime<Utc>,
    #[diesel(sql_type = Jsonb)]
    payload: Value,
}

#[derive(Debug, Clone, QueryableByName)]
struct ReceiptRow {
    #[diesel(sql_type = SqlUuid)]
    subscription_id: Uuid,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    quote_id: Option<Uuid>,
    #[diesel(sql_type = Text)]
    outcome: String,
    #[diesel(sql_type = Jsonb)]
    response: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct UpgradeReceipt {
    pub subscription_id: Uuid,
    pub quote_id: Option<Uuid>,
    pub outcome: String,
    pub response: Value,
}

#[derive(Debug, Clone, QueryableByName)]
struct PayloadRow {
    #[diesel(sql_type = Jsonb)]
    payload: Value,
}

fn commerce_period_to_plan(period: CommercePeriod) -> Option<BillingPeriod> {
    match period {
        CommercePeriod::Monthly => Some(BillingPeriod::Monthly),
        CommercePeriod::Yearly => Some(BillingPeriod::Yearly),
        CommercePeriod::OneTime => None,
    }
}

fn quote_status_str(status: QuoteStatus) -> &'static str {
    match status {
        QuoteStatus::Draft => "draft",
        QuoteStatus::Review => "review",
        QuoteStatus::Accepted => "accepted",
        QuoteStatus::Consumed => "consumed",
        QuoteStatus::Expired => "expired",
        QuoteStatus::Superseded => "superseded",
    }
}

fn parse_plan_period(raw: &str) -> Option<BillingPeriod> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "monthly" | "month" | "mo" => Some(BillingPeriod::Monthly),
        "yearly" | "annual" | "annually" | "year" | "yr" => Some(BillingPeriod::Yearly),
        _ => None,
    }
}

fn non_negative_u64(value: i64) -> Option<u64> {
    u64::try_from(value).ok()
}

impl DurableUpgradeQuote {
    /// Convert the durable row into the exact server quote shape after
    /// rejecting impossible/negative amounts.
    pub fn to_server_quote(&self) -> Result<ServerPriceQuote, UpgradeRejection> {
        let unit_amount_minor =
            non_negative_u64(self.unit_amount_minor).ok_or(UpgradeRejection::QuoteMismatch)?;
        let recurring_amount_minor = non_negative_u64(self.recurring_amount_minor)
            .ok_or(UpgradeRejection::QuoteMismatch)?;
        let amount_due_today_minor = non_negative_u64(self.due_now_minor)
            .ok_or(UpgradeRejection::QuoteMismatch)?;
        let total_minor =
            non_negative_u64(self.total_minor).ok_or(UpgradeRejection::QuoteMismatch)?;
        let subtotal = non_negative_u64(self.subtotal_minor)
            .ok_or(UpgradeRejection::QuoteMismatch)?;
        let discount = non_negative_u64(self.discount_minor)
            .ok_or(UpgradeRejection::QuoteMismatch)?;
        let tax = non_negative_u64(self.tax_minor).ok_or(UpgradeRejection::QuoteMismatch)?;
        if subtotal.checked_sub(discount).and_then(|v| v.checked_add(tax))
            != Some(total_minor)
            || amount_due_today_minor > total_minor
            || self.valid_until <= self.issued_at
        {
            return Err(UpgradeRejection::QuoteMismatch);
        }
        Ok(ServerPriceQuote {
            quote_id: self.quote_id,
            quote_revision: self.quote_revision,
            customer_account_branch_id: self.customer_account_branch_id,
            seller_branch_id: self.seller_branch_id,
            offer_id: self.offer_id,
            offer_revision: self.offer_revision,
            offer_code: self.offer_code.clone(),
            technical_plan_id: self.entitlement_plan.clone(),
            sku: self.sku.clone(),
            display_name: display_label_for_plan("shared")
                .unwrap_or("Standard")
                .to_string(),
            term: self.term,
            currency: normalize_currency(&self.currency),
            unit_amount_minor,
            recurring_amount_minor,
            amount_due_today_minor,
            total_minor,
            trial_days: (self.trial_days > 0).then_some(self.trial_days),
            expires_at: self.valid_until,
            issued_at: self.issued_at,
            terms_version: self.terms_version.clone(),
            status: self.status.clone(),
        })
    }
}

/// Persist a server-computed immutable quote snapshot. Re-persisting an
/// uncommitted quote revision updates it; accepted/consumed revisions never
/// move backwards.
pub fn persist_quote_snapshot(
    conn: &mut PgConnection,
    quote: &QuoteSnapshot,
) -> QueryResult<()> {
    let period_str = match quote.period {
        CommercePeriod::Monthly => "monthly",
        CommercePeriod::Yearly => "yearly",
        CommercePeriod::OneTime => "one_time",
    };
    let payload = serde_json::to_value(quote)
        .map_err(|e| diesel::result::Error::SerializationError(Box::new(e)))?;
    diesel::sql_query(
        "INSERT INTO billing_subscription_quotes \
         (id, quote_revision, customer_account_branch_id, customer_account_org_id, \
          seller_branch_id, offer_id, offer_revision, offer_code, sku, entitlement_plan, \
          period, quantity, currency, unit_amount_minor, subtotal_minor, discount_minor, \
          tax_minor, total_minor, due_now_minor, recurring_amount_minor, trial_days, \
          terms_version, status, issued_at, valid_until, accepted_at, idempotency_key, \
          payload, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, \
                 $16, $17, $18, $19, $20, $21, $22, $23, $24, $25, $26, $27, $28, NOW(), NOW()) \
         ON CONFLICT (id) DO UPDATE SET \
            quote_revision = EXCLUDED.quote_revision, \
            customer_account_branch_id = EXCLUDED.customer_account_branch_id, \
            customer_account_org_id = EXCLUDED.customer_account_org_id, \
            seller_branch_id = EXCLUDED.seller_branch_id, \
            offer_id = EXCLUDED.offer_id, \
            offer_revision = EXCLUDED.offer_revision, \
            offer_code = EXCLUDED.offer_code, \
            sku = EXCLUDED.sku, \
            entitlement_plan = EXCLUDED.entitlement_plan, \
            period = EXCLUDED.period, \
            quantity = EXCLUDED.quantity, \
            currency = EXCLUDED.currency, \
            unit_amount_minor = EXCLUDED.unit_amount_minor, \
            subtotal_minor = EXCLUDED.subtotal_minor, \
            discount_minor = EXCLUDED.discount_minor, \
            tax_minor = EXCLUDED.tax_minor, \
            total_minor = EXCLUDED.total_minor, \
            due_now_minor = EXCLUDED.due_now_minor, \
            recurring_amount_minor = EXCLUDED.recurring_amount_minor, \
            trial_days = EXCLUDED.trial_days, \
            terms_version = EXCLUDED.terms_version, \
            status = EXCLUDED.status, \
            issued_at = EXCLUDED.issued_at, \
            valid_until = EXCLUDED.valid_until, \
            accepted_at = EXCLUDED.accepted_at, \
            idempotency_key = EXCLUDED.idempotency_key, \
            payload = EXCLUDED.payload, \
            updated_at = NOW() \
         WHERE billing_subscription_quotes.status IN ('draft', 'review') \
           AND EXCLUDED.quote_revision >= billing_subscription_quotes.quote_revision",
    )
    .bind::<SqlUuid, _>(quote.quote_id)
    .bind::<Int4, _>(quote.quote_revision as i32)
    .bind::<SqlUuid, _>(quote.customer_account_branch_id)
    .bind::<SqlUuid, _>(quote.customer_account_org_id)
    .bind::<SqlUuid, _>(quote.seller_branch_id)
    .bind::<SqlUuid, _>(quote.offer_id)
    .bind::<BigInt, _>(quote.offer_revision as i64)
    .bind::<Text, _>(&quote.offer_code)
    .bind::<Text, _>(&quote.sku)
    .bind::<Text, _>(&quote.entitlement_plan)
    .bind::<Text, _>(period_str)
    .bind::<BigInt, _>(quote.quantity)
    .bind::<Text, _>(normalize_currency(&quote.currency))
    .bind::<BigInt, _>(quote.unit_amount_minor)
    .bind::<BigInt, _>(quote.subtotal_minor)
    .bind::<BigInt, _>(quote.discount_minor)
    .bind::<BigInt, _>(quote.tax_minor)
    .bind::<BigInt, _>(quote.total_minor)
    .bind::<BigInt, _>(quote.due_now_minor)
    .bind::<BigInt, _>(quote.recurring_amount_minor)
    .bind::<Int4, _>(quote.trial_days as i32)
    .bind::<Text, _>(&quote.terms_version)
    .bind::<Text, _>(quote_status_str(quote.status))
    .bind::<Timestamptz, _>(quote.issued_at)
    .bind::<Timestamptz, _>(quote.valid_until)
    .bind::<Nullable<Timestamptz>, _>(quote.accepted_at)
    .bind::<Nullable<Text>, _>(quote.idempotency_key.as_deref())
    .bind::<Jsonb, _>(payload)
    .execute(conn)?;
    Ok(())
}

/// Load a durable quote snapshot payload by id (used by quote reads after a
/// process restart).
pub fn load_quote_snapshot(
    conn: &mut PgConnection,
    quote_id: Uuid,
) -> QueryResult<Option<QuoteSnapshot>> {
    let row = diesel::sql_query(
        "SELECT payload FROM billing_subscription_quotes WHERE id = $1 LIMIT 1",
    )
    .bind::<SqlUuid, _>(quote_id)
    .get_result::<PayloadRow>(conn)
    .optional()?;
    match row {
        Some(row) => {
            let quote = serde_json::from_value::<QuoteSnapshot>(row.payload).map_err(|e| {
                diesel::result::Error::DeserializationError(Box::new(e))
            })?;
            Ok(Some(quote))
        }
        None => Ok(None),
    }
}

/// Load the durable quote row. Callers must still verify account scope,
/// seller/offer revision and expiry before using it.
pub fn load_durable_quote(
    conn: &mut PgConnection,
    quote_id: Uuid,
) -> QueryResult<Option<DurableUpgradeQuote>> {
    let row = billing_subscription_quotes::table
        .filter(billing_subscription_quotes::id.eq(quote_id))
        .first::<QuoteRow>(conn)
        .optional()?;
    let Some(row) = row else {
        return Ok(None);
    };
    let term = parse_plan_period(&row.period).unwrap_or(BillingPeriod::Monthly);
    Ok(Some(DurableUpgradeQuote {
        quote_id: row.id,
        quote_revision: u32::try_from(row.quote_revision).unwrap_or(0),
        customer_account_branch_id: row.customer_account_branch_id,
        customer_account_org_id: row.customer_account_org_id,
        seller_branch_id: row.seller_branch_id,
        offer_id: row.offer_id,
        offer_revision: u64::try_from(row.offer_revision).unwrap_or(0),
        offer_code: row.offer_code,
        sku: row.sku,
        entitlement_plan: row.entitlement_plan,
        term,
        quantity: row.quantity,
        currency: normalize_currency(&row.currency),
        unit_amount_minor: row.unit_amount_minor,
        subtotal_minor: row.subtotal_minor,
        discount_minor: row.discount_minor,
        tax_minor: row.tax_minor,
        total_minor: row.total_minor,
        due_now_minor: row.due_now_minor,
        recurring_amount_minor: row.recurring_amount_minor,
        trial_days: u32::try_from(row.trial_days).unwrap_or(0),
        terms_version: row.terms_version,
        status: row.status,
        issued_at: row.issued_at,
        valid_until: row.valid_until,
        accepted_at: row.accepted_at,
        idempotency_key: row.idempotency_key,
    }))
}

fn parse_utc_json(value: &Value) -> Option<DateTime<Utc>> {
    let raw = value.as_str()?;
    DateTime::parse_from_rfc3339(raw)
        .ok()
        .map(|parsed| parsed.with_timezone(&Utc))
}

fn parse_date_json(value: &Value) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(value.as_str()?, "%Y-%m-%d").ok()
}

fn parse_price_json(value: &Value) -> Option<BigDecimal> {
    match value {
        Value::String(text) => BigDecimal::from_str(text.trim()).ok(),
        Value::Number(number) => BigDecimal::from_str(&number.to_string()).ok(),
        _ => None,
    }
}

fn uuid_field(value: &Value, key: &str) -> Option<Uuid> {
    value
        .get(key)
        .and_then(Value::as_str)
        .and_then(|raw| Uuid::parse_str(raw).ok())
}

fn string_field<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

/// Pure verification of a durable quote against the seller's persisted
/// published offer revision JSON. This checks the seller branch, offer
/// identity/revision, plan/SKU, period, currency, trial and unit price.
pub fn verify_offer_revision_payload(
    payload: &Value,
    quote: &DurableUpgradeQuote,
) -> Result<(), UpgradeRejection> {
    let revisions = payload
        .get("revisions")
        .and_then(Value::as_object)
        .ok_or(UpgradeRejection::QuoteMismatch)?;
    let revision = revisions
        .values()
        .filter_map(Value::as_array)
        .flat_map(|list| list.iter())
        .find(|candidate| {
            uuid_field(candidate, "offer_id") == Some(quote.offer_id)
                && candidate.get("revision").and_then(Value::as_u64) == Some(quote.offer_revision)
        })
        .ok_or(UpgradeRejection::QuoteMismatch)?;
    if uuid_field(revision, "seller_branch_id") != Some(quote.seller_branch_id)
        || string_field(revision, "offer_code")
            .map(|code| !code.eq_ignore_ascii_case(quote.offer_code.as_str()))
            .unwrap_or(true)
        || string_field(revision, "sku")
            .map(|sku| !sku.eq_ignore_ascii_case(quote.sku.as_str()))
            .unwrap_or(true)
        || string_field(revision, "entitlement_plan")
            .and_then(canonical_plan_id)
            != Some("shared")
    {
        return Err(UpgradeRejection::QuoteMismatch);
    }
    let offer_period = string_field(revision, "period")
        .and_then(CommercePeriod::parse)
        .and_then(commerce_period_to_plan)
        .ok_or(UpgradeRejection::QuoteMismatch)?;
    if offer_period != quote.term
        || string_field(revision, "currency")
            .map(|currency| normalize_currency(currency) != quote.currency)
            .unwrap_or(true)
    {
        return Err(UpgradeRejection::PriceNotPublished {
            plan_id: "shared".to_string(),
            term: quote.term,
            currency: quote.currency.clone(),
        });
    }
    let unit_price = revision
        .get("unit_price")
        .and_then(parse_price_json)
        .ok_or(UpgradeRejection::PlanHasNoFixedPrice)?;
    let unit_minor = to_minor_units(&unit_price, &quote.currency)
        .map_err(|_| UpgradeRejection::PlanHasNoFixedPrice)?;
    if unit_minor < 0 || unit_minor != quote.unit_amount_minor {
        return Err(UpgradeRejection::QuoteMismatch);
    }
    let trial_days = revision
        .get("trial")
        .and_then(|trial| trial.get("days"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    if trial_days != u64::from(quote.trial_days) {
        return Err(UpgradeRejection::QuoteMismatch);
    }
    if revision.get("product_active").and_then(Value::as_bool) != Some(true)
        || revision.get("price_list_active").and_then(Value::as_bool) != Some(true)
    {
        return Err(UpgradeRejection::PriceNotPublished {
            plan_id: "shared".to_string(),
            term: quote.term,
            currency: quote.currency.clone(),
        });
    }
    let effective_from = revision
        .get("effective_from")
        .and_then(parse_utc_json)
        .ok_or(UpgradeRejection::QuoteMismatch)?;
    if quote.issued_at < effective_from {
        return Err(UpgradeRejection::PriceNotPublished {
            plan_id: "shared".to_string(),
            term: quote.term,
            currency: quote.currency.clone(),
        });
    }
    if let Some(until_value) = revision.get("effective_until").filter(|value| !value.is_null()) {
        let until = parse_utc_json(until_value).ok_or(UpgradeRejection::QuoteMismatch)?;
        if quote.issued_at >= until {
            return Err(UpgradeRejection::PriceNotPublished {
                plan_id: "shared".to_string(),
                term: quote.term,
                currency: quote.currency.clone(),
            });
        }
    }
    let issued_day = quote.issued_at.date_naive();
    if let Some(from_value) = revision
        .get("price_list_valid_from")
        .filter(|value| !value.is_null())
    {
        let from = parse_date_json(from_value).ok_or(UpgradeRejection::QuoteMismatch)?;
        if issued_day < from {
            return Err(UpgradeRejection::PriceNotPublished {
                plan_id: "shared".to_string(),
                term: quote.term,
                currency: quote.currency.clone(),
            });
        }
    }
    if let Some(until_value) = revision
        .get("price_list_valid_until")
        .filter(|value| !value.is_null())
    {
        let until = parse_date_json(until_value).ok_or(UpgradeRejection::QuoteMismatch)?;
        if issued_day > until {
            return Err(UpgradeRejection::PriceNotPublished {
                plan_id: "shared".to_string(),
                term: quote.term,
                currency: quote.currency.clone(),
            });
        }
    }
    Ok(())
}

/// Verify the durable quote against the seller's persisted published offer
/// revision. Missing seller catalogs fail closed.
pub fn verify_quote_against_published_offer(
    conn: &mut PgConnection,
    quote: &DurableUpgradeQuote,
) -> QueryResult<Result<(), UpgradeRejection>> {
    if quote.seller_branch_id.is_nil() {
        return Ok(Err(UpgradeRejection::QuoteMismatch));
    }
    let row = diesel::sql_query(
        "SELECT payload FROM products_cloud_catalogs WHERE seller_branch_id = $1 LIMIT 1",
    )
    .bind::<SqlUuid, _>(quote.seller_branch_id)
    .get_result::<PayloadRow>(conn)
    .optional()?;
    let Some(row) = row else {
        return Ok(Err(UpgradeRejection::QuoteMismatch));
    };
    Ok(verify_offer_revision_payload(&row.payload, quote))
}

pub const EVIDENCE_TRIAL_VOUCHER: &str = "trial_voucher";
pub const EVIDENCE_SETTLEMENT_CONFIRMED: &str = "settlement_confirmed";
pub const EVIDENCE_SETTLEMENT_DECLINED: &str = "settlement_declined";

/// Record durable activation evidence for a quote. Evidence is branch-scoped
/// and idempotent on `(quote_id, kind, reference)`.
#[allow(clippy::too_many_arguments)]
pub fn record_quote_evidence(
    conn: &mut PgConnection,
    quote_id: Uuid,
    branch_id: Uuid,
    kind: &str,
    reference: &str,
    amount_minor: i64,
    currency: Option<&str>,
    trial_days: Option<i32>,
    recorded_at: DateTime<Utc>,
    payload: &Value,
) -> QueryResult<()> {
    let normalized_currency = currency.map(normalize_currency);
    diesel::sql_query(
        "INSERT INTO billing_subscription_quote_evidence \
         (id, quote_id, branch_id, kind, reference, amount_minor, currency, trial_days, \
          recorded_at, payload) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) \
         ON CONFLICT (quote_id, kind, reference) DO UPDATE SET \
            branch_id = EXCLUDED.branch_id, \
            amount_minor = EXCLUDED.amount_minor, \
            currency = EXCLUDED.currency, \
            trial_days = EXCLUDED.trial_days, \
            recorded_at = EXCLUDED.recorded_at, \
            payload = EXCLUDED.payload",
    )
    .bind::<SqlUuid, _>(Uuid::new_v4())
    .bind::<SqlUuid, _>(quote_id)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<Text, _>(kind)
    .bind::<Text, _>(reference)
    .bind::<BigInt, _>(amount_minor)
    .bind::<Nullable<Text>, _>(normalized_currency.as_deref())
    .bind::<Nullable<Int4>, _>(trial_days)
    .bind::<Timestamptz, _>(recorded_at)
    .bind::<Jsonb, _>(payload)
    .execute(conn)?;
    Ok(())
}

pub fn record_trial_voucher_evidence(
    conn: &mut PgConnection,
    quote_id: Uuid,
    branch_id: Uuid,
    voucher_id: Option<Uuid>,
    reference: &str,
    trial_days: u32,
    recorded_at: DateTime<Utc>,
) -> QueryResult<()> {
    let payload = serde_json::json!({
        "voucher_id": voucher_id.map(|id| id.to_string()),
        "voucher_code": reference,
        "trial_days": trial_days,
    });
    record_quote_evidence(
        conn,
        quote_id,
        branch_id,
        EVIDENCE_TRIAL_VOUCHER,
        reference,
        0,
        None,
        Some(i32::try_from(trial_days).unwrap_or(i32::MAX)),
        recorded_at,
        &payload,
    )
}

pub fn record_settlement_confirmed_evidence(
    conn: &mut PgConnection,
    quote_id: Uuid,
    branch_id: Uuid,
    reference: &str,
    amount_minor: u64,
    currency: &str,
    recorded_at: DateTime<Utc>,
    invoice_id: Option<Uuid>,
    session_id: Option<&str>,
) -> QueryResult<()> {
    let payload = serde_json::json!({
        "invoice_id": invoice_id.map(|id| id.to_string()),
        "session_id": session_id,
        "amount_minor": amount_minor,
        "currency": normalize_currency(currency),
    });
    record_quote_evidence(
        conn,
        quote_id,
        branch_id,
        EVIDENCE_SETTLEMENT_CONFIRMED,
        reference,
        i64::try_from(amount_minor).unwrap_or(i64::MAX),
        Some(currency),
        None,
        recorded_at,
        &payload,
    )
}

pub fn record_settlement_declined_evidence(
    conn: &mut PgConnection,
    quote_id: Uuid,
    branch_id: Uuid,
    reference: &str,
    reason: Option<&str>,
    recorded_at: DateTime<Utc>,
) -> QueryResult<()> {
    let payload = serde_json::json!({ "reason": reason });
    record_quote_evidence(
        conn,
        quote_id,
        branch_id,
        EVIDENCE_SETTLEMENT_DECLINED,
        reference,
        0,
        None,
        None,
        recorded_at,
        &payload,
    )
}

/// Load the latest settlement decision and latest trial voucher evidence for
/// one quote in the verified account branch.
pub fn load_upgrade_evidence(
    conn: &mut PgConnection,
    quote_id: Uuid,
    branch_id: Uuid,
) -> QueryResult<UpgradeEvidence> {
    let settlement = diesel::sql_query(
        "SELECT kind, reference, amount_minor, currency, trial_days, recorded_at, payload \
         FROM billing_subscription_quote_evidence \
         WHERE quote_id = $1 AND branch_id = $2 \
           AND kind IN ('settlement_confirmed', 'settlement_declined') \
         ORDER BY recorded_at DESC, id DESC LIMIT 1",
    )
    .bind::<SqlUuid, _>(quote_id)
    .bind::<SqlUuid, _>(branch_id)
    .get_result::<EvidenceRow>(conn)
    .optional()?
    .and_then(|row| match row.kind.as_str() {
        EVIDENCE_SETTLEMENT_CONFIRMED => Some(SettlementEvidence::Confirmed {
            reference: row.reference,
            amount_minor: u64::try_from(row.amount_minor).unwrap_or(0),
            currency: row.currency.unwrap_or_default(),
            recorded_at: row.recorded_at,
        }),
        EVIDENCE_SETTLEMENT_DECLINED => Some(SettlementEvidence::Declined {
            reference: row.reference,
            reason: row
                .payload
                .get("reason")
                .and_then(Value::as_str)
                .map(str::to_string),
            recorded_at: row.recorded_at,
        }),
        _ => None,
    });
    let trial_voucher = diesel::sql_query(
        "SELECT kind, reference, amount_minor, currency, trial_days, recorded_at, payload \
         FROM billing_subscription_quote_evidence \
         WHERE quote_id = $1 AND branch_id = $2 AND kind = 'trial_voucher' \
         ORDER BY recorded_at DESC, id DESC LIMIT 1",
    )
    .bind::<SqlUuid, _>(quote_id)
    .bind::<SqlUuid, _>(branch_id)
    .get_result::<EvidenceRow>(conn)
    .optional()?
    .map(|row| TrialVoucherEvidence {
        voucher_id: row
            .payload
            .get("voucher_id")
            .and_then(Value::as_str)
            .and_then(|raw| Uuid::parse_str(raw).ok()),
        reference: row.reference,
        trial_days: u32::try_from(row.trial_days.unwrap_or(0)).unwrap_or(0),
        redeemed_at: row.recorded_at,
    });
    Ok(UpgradeEvidence {
        settlement,
        trial_voucher,
    })
}

/// Load the durable idempotency receipt for `(branch_id, idempotency_key)`.
pub fn load_upgrade_receipt(
    conn: &mut PgConnection,
    branch_id: Uuid,
    idempotency_key: &str,
) -> QueryResult<Option<UpgradeReceipt>> {
    let row = diesel::sql_query(
        "SELECT subscription_id, quote_id, outcome, response \
         FROM billing_subscription_upgrade_receipts \
         WHERE branch_id = $1 AND idempotency_key = $2 LIMIT 1",
    )
    .bind::<SqlUuid, _>(branch_id)
    .bind::<Text, _>(idempotency_key)
    .get_result::<ReceiptRow>(conn)
    .optional()?;
    Ok(row.map(|row| UpgradeReceipt {
        subscription_id: row.subscription_id,
        quote_id: row.quote_id,
        outcome: row.outcome,
        response: row.response,
    }))
}

/// Insert the receipt under the unique `(branch_id, idempotency_key)` key.
/// Returns `false` when another writer already owns that key.
pub fn insert_upgrade_receipt(
    conn: &mut PgConnection,
    branch_id: Uuid,
    idempotency_key: &str,
    subscription_id: Uuid,
    quote_id: Option<Uuid>,
    outcome: &str,
    response: &Value,
) -> QueryResult<bool> {
    let affected = diesel::sql_query(
        "INSERT INTO billing_subscription_upgrade_receipts \
         (branch_id, idempotency_key, subscription_id, quote_id, outcome, response, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, NOW()) \
         ON CONFLICT (branch_id, idempotency_key) DO NOTHING",
    )
    .bind::<SqlUuid, _>(branch_id)
    .bind::<Text, _>(idempotency_key)
    .bind::<SqlUuid, _>(subscription_id)
    .bind::<Nullable<SqlUuid>, _>(quote_id)
    .bind::<Text, _>(outcome)
    .bind::<Jsonb, _>(response)
    .execute(conn)?;
    Ok(affected == 1)
}

/// Mark a quote consumed once the in-place transition commits.
pub fn mark_quote_consumed(
    conn: &mut PgConnection,
    quote_id: Uuid,
    accepted_at: DateTime<Utc>,
) -> QueryResult<usize> {
    diesel::sql_query(
        "UPDATE billing_subscription_quotes \
         SET status = 'consumed', accepted_at = COALESCE(accepted_at, $2), updated_at = $2 \
         WHERE id = $1 AND status IN ('draft', 'review', 'accepted')",
    )
    .bind::<SqlUuid, _>(quote_id)
    .bind::<Timestamptz, _>(accepted_at)
    .execute(conn)
}

