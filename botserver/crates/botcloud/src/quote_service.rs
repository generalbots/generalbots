//! Authenticated quote service: server-priced snapshots, confirmation with
//! renewed consent, idempotent order intent, draft invoice and payment session
//! binding. No totals ever come from a URL, hidden field or browser arithmetic.

use crate::settlement::{
    price_mapping_matches, validate_paid_sale, ProcessorPriceMapping, SettlementEnvironment,
    SettlementProfile, SettlementRefusal,
};
use botbilling::commerce::{
    normalize_currency, QuoteError, QuoteSnapshot, QuoteStatus,
};
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Int4, Jsonb, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use uuid::Uuid;

#[path = "quote_service_types.rs"]
mod quote_service_types;
pub use quote_service_types::*;

pub const CURRENT_TERMS_VERSION: &str = "2026-12";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuoteRefusal {
    MissingIdempotencyKey,
    AccountMismatch,
    QuoteRevisionMismatch { expected: u32, actual: u32 },
    OfferRevisionMismatch { expected: u64, actual: u64 },
    QuoteExpired,
    QuoteNotReviewable,
    TermsVersionChanged,
    VoucherAllowanceExhausted,
    ZeroValuePaidQuoteRefused,
    IdempotencyKeyReuse,
    OrderNotFound,
    OrderNotPayable,
    InvoiceMismatch,
    InvoiceAlreadyBound,
    PaymentAccountMismatch,
    PaymentSessionAlreadyBound,
    QuoteService(SettlementRefusal),
    ProcessorPriceMissing,
    ProcessorPriceMismatch,
}

#[derive(Debug, Clone, PartialEq)]
pub enum QuoteServiceError {
    DuplicateQuote,
    QuoteNotFound,
    CannotRepriceCommittedQuote,
    Compute(QuoteError),
    Refused(QuoteRefusal),
}

impl From<QuoteError> for QuoteServiceError {
    fn from(error: QuoteError) -> Self {
        Self::Compute(error)
    }
}

pub fn global_quote_service() -> &'static Mutex<QuoteService> {
    static SERVICE: OnceLock<Mutex<QuoteService>> = OnceLock::new();
    SERVICE.get_or_init(|| Mutex::new(QuoteService::new()))
}

#[derive(Debug, Clone, PartialEq)]
pub struct QuoteConfirmation {
    pub quote: QuoteSnapshot,
    pub order: OrderIntent,
    pub existing: bool,
}

pub struct ConfirmQuoteRequest<'a> {
    pub quote_id: Uuid,
    pub quote_revision: u32,
    pub expected_offer_revision: Option<u64>,
    pub account_branch_id: Uuid,
    pub account_org_id: Uuid,
    pub idempotency_key: &'a str,
    pub current_terms_version: &'a str,
    pub voucher_remaining_uses: Option<u32>,
    pub settlement_profile: Option<&'a SettlementProfile>,
    pub processor_price: Option<&'a ProcessorPriceMapping>,
    pub now: DateTime<Utc>,
}

#[derive(Debug, Default, Clone)]
pub struct QuoteService {
    quotes: HashMap<Uuid, QuoteSnapshot>,
    history: HashMap<(Uuid, u32), QuoteSnapshot>,
    orders: HashMap<Uuid, OrderIntent>,
    idempotency_orders: HashMap<String, Uuid>,
}

impl QuoteService {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn create_quote(&mut self, quote: QuoteSnapshot) -> Result<QuoteSnapshot, QuoteServiceError> {
        if self.quotes.contains_key(&quote.quote_id) {
            return Err(QuoteServiceError::DuplicateQuote);
        }
        self.history
            .insert((quote.quote_id, quote.quote_revision), quote.clone());
        self.quotes.insert(quote.quote_id, quote.clone());
        Ok(quote)
    }

    pub fn get_quote(&self, quote_id: Uuid) -> Option<&QuoteSnapshot> {
        self.quotes.get(&quote_id)
    }

    pub fn get_quote_revision(&self, quote_id: Uuid, quote_revision: u32) -> Option<&QuoteSnapshot> {
        self.history.get(&(quote_id, quote_revision))
    }

    /// Replace an uncommitted review after a price/term change. Accepted or
    /// consumed quotes can never be repriced; accepted invoices and renewed
    /// contracts keep their original revision.
    pub fn supersede_uncommitted(
        &mut self,
        quote_id: Uuid,
        mut updated: QuoteSnapshot,
    ) -> Result<QuoteSnapshot, QuoteServiceError> {
        let current = self
            .quotes
            .get(&quote_id)
            .cloned()
            .ok_or(QuoteServiceError::QuoteNotFound)?;
        if matches!(
            current.status,
            QuoteStatus::Accepted | QuoteStatus::Consumed
        ) {
            return Err(QuoteServiceError::CannotRepriceCommittedQuote);
        }
        if updated.quote_id != quote_id {
            return Err(QuoteServiceError::QuoteNotFound);
        }
        if updated.customer_account_branch_id != current.customer_account_branch_id
            || updated.customer_account_org_id != current.customer_account_org_id
            || updated.seller_branch_id != current.seller_branch_id
        {
            return Err(QuoteServiceError::Refused(QuoteRefusal::AccountMismatch));
        }
        let next_revision = current.quote_revision.saturating_add(1);
        updated.quote_revision = next_revision;
        updated.status = QuoteStatus::Review;
        updated.accepted_at = None;
        updated.quote_id = quote_id;
        let mut superseded = current;
        superseded.status = QuoteStatus::Superseded;
        self.history
            .insert((quote_id, superseded.quote_revision), superseded.clone());
        self.quotes.insert(quote_id, superseded);
        self.history
            .insert((quote_id, next_revision), updated.clone());
        self.quotes.insert(quote_id, updated.clone());
        Ok(updated)
    }

    pub fn confirm_quote(
        &mut self,
        request: ConfirmQuoteRequest<'_>,
    ) -> Result<QuoteConfirmation, QuoteServiceError> {
        let key = request.idempotency_key.trim();
        if key.is_empty() {
            return Err(QuoteServiceError::Refused(QuoteRefusal::MissingIdempotencyKey));
        }
        if let Some(existing_order_id) = self.idempotency_orders.get(key).copied() {
            if let Some(order) = self.orders.get(&existing_order_id) {
                if order.quote_id == request.quote_id
                    && order.quote_revision == request.quote_revision
                    && order.customer_account_branch_id == request.account_branch_id
                    && order.customer_account_org_id == request.account_org_id
                {
                    let quote = self
                        .quotes
                        .get(&request.quote_id)
                        .cloned()
                        .ok_or(QuoteServiceError::QuoteNotFound)?;
                    return Ok(QuoteConfirmation {
                        quote,
                        order: order.clone(),
                        existing: true,
                    });
                }
            }
            return Err(QuoteServiceError::Refused(QuoteRefusal::IdempotencyKeyReuse));
        }

        let quote = self
            .quotes
            .get(&request.quote_id)
            .cloned()
            .ok_or(QuoteServiceError::QuoteNotFound)?;
        if quote.customer_account_branch_id != request.account_branch_id
            || quote.customer_account_org_id != request.account_org_id
        {
            return Err(QuoteServiceError::Refused(QuoteRefusal::AccountMismatch));
        }
        if quote.quote_revision != request.quote_revision {
            return Err(QuoteServiceError::Refused(
                QuoteRefusal::QuoteRevisionMismatch {
                    expected: request.quote_revision,
                    actual: quote.quote_revision,
                },
            ));
        }
        if !matches!(quote.status, QuoteStatus::Draft | QuoteStatus::Review) {
            return Err(QuoteServiceError::Refused(QuoteRefusal::QuoteNotReviewable));
        }
        if quote.is_expired(request.now) {
            return Err(QuoteServiceError::Refused(QuoteRefusal::QuoteExpired));
        }
        if let Some(expected) = request.expected_offer_revision {
            if expected != quote.offer_revision {
                return Err(QuoteServiceError::Refused(
                    QuoteRefusal::OfferRevisionMismatch {
                        expected,
                        actual: quote.offer_revision,
                    },
                ));
            }
        }
        if quote.terms_version != request.current_terms_version {
            return Err(QuoteServiceError::Refused(QuoteRefusal::TermsVersionChanged));
        }
        if quote.promotion_code.is_some()
            && matches!(request.voucher_remaining_uses, Some(0))
        {
            return Err(QuoteServiceError::Refused(
                QuoteRefusal::VoucherAllowanceExhausted,
            ));
        }

        let transition = if quote.total_minor == 0 {
            if quote.trial_days > 0 && quote.period.is_recurring() {
                CheckoutTransition::TrialStart
            } else if quote.entitlement_plan.eq_ignore_ascii_case("free") {
                CheckoutTransition::FreeActivation
            } else {
                return Err(QuoteServiceError::Refused(
                    QuoteRefusal::ZeroValuePaidQuoteRefused,
                ));
            }
        } else if quote.trial_days > 0
            && quote.period.is_recurring()
            && quote.due_now_minor == 0
        {
            CheckoutTransition::TrialStart
        } else {
            CheckoutTransition::PaidCheckout
        };

        let mut settlement_account_reference = None;
        let mut settlement_environment = None;
        if transition == CheckoutTransition::PaidCheckout {
            validate_paid_sale(
                request.settlement_profile,
                quote.seller_branch_id,
                &quote.currency,
                quote.due_now_minor,
            )
            .map_err(|refusal| QuoteServiceError::Refused(QuoteRefusal::QuoteService(refusal)))?;
            let profile = request
                .settlement_profile
                .ok_or(QuoteServiceError::Refused(QuoteRefusal::QuoteService(
                    SettlementRefusal::MissingSettlementProfile,
                )))?;
            let mapping = request.processor_price.ok_or(QuoteServiceError::Refused(
                QuoteRefusal::ProcessorPriceMissing,
            ))?;
            if !price_mapping_matches(
                mapping,
                quote.seller_branch_id,
                &profile.account_reference,
                profile.environment,
                quote.offer_id,
                quote.offer_revision,
                &quote.currency,
                quote.period.as_str(),
            ) {
                return Err(QuoteServiceError::Refused(
                    QuoteRefusal::ProcessorPriceMismatch,
                ));
            }
            settlement_account_reference = Some(profile.account_reference.clone());
            settlement_environment = Some(profile.environment);
        }

        let order_id = Uuid::new_v4();
        let order = OrderIntent {
            order_id,
            idempotency_key: key.to_string(),
            quote_id: quote.quote_id,
            quote_revision: quote.quote_revision,
            customer_account_branch_id: quote.customer_account_branch_id,
            customer_account_org_id: quote.customer_account_org_id,
            seller_branch_id: quote.seller_branch_id,
            legal_issuer: quote.legal_issuer.clone(),
            offer_id: quote.offer_id,
            offer_revision: quote.offer_revision,
            currency: quote.currency.clone(),
            total_minor: quote.total_minor,
            due_now_minor: quote.due_now_minor,
            transition,
            status: OrderStatus::Draft,
            invoice_id: None,
            processor_session_id: None,
            settlement_account_reference,
            settlement_environment,
            accepted_at: request.now,
            created_at: request.now,
        };
        let mut accepted = quote;
        accepted.status = QuoteStatus::Accepted;
        accepted.accepted_at = Some(request.now);
        accepted.idempotency_key = Some(key.to_string());
        self.history
            .insert((accepted.quote_id, accepted.quote_revision), accepted.clone());
        self.quotes.insert(accepted.quote_id, accepted.clone());
        self.idempotency_orders.insert(key.to_string(), order_id);
        self.orders.insert(order_id, order.clone());
        Ok(QuoteConfirmation {
            quote: accepted,
            order,
            existing: false,
        })
    }

    pub fn attach_invoice(
        &mut self,
        request: InvoiceAttach<'_>,
    ) -> Result<OrderIntent, QuoteServiceError> {
        let order = self
            .orders
            .get(&request.order_id)
            .cloned()
            .ok_or(QuoteServiceError::Refused(QuoteRefusal::OrderNotFound))?;
        if matches!(order.status, OrderStatus::Cancelled | OrderStatus::Paid) {
            return Err(QuoteServiceError::Refused(QuoteRefusal::OrderNotPayable));
        }
        if let Some(existing) = order.invoice_id {
            if existing != request.invoice_id {
                return Err(QuoteServiceError::Refused(QuoteRefusal::InvoiceAlreadyBound));
            }
        }
        let consistent = order.seller_branch_id == request.issuer_branch_id
            && order.customer_account_branch_id == request.customer_branch_id
            && order.customer_account_org_id == request.customer_org_id
            && order.offer_id == request.offer_id
            && order.offer_revision == request.offer_revision
            && order.currency == normalize_currency(request.currency)
            && order.total_minor == request.total_minor
            && order.due_now_minor == request.amount_due_minor;
        if !consistent {
            return Err(QuoteServiceError::Refused(QuoteRefusal::InvoiceMismatch));
        }
        if order.invoice_id == Some(request.invoice_id) {
            return Ok(order);
        }
        let updated = self
            .orders
            .get_mut(&request.order_id)
            .ok_or(QuoteServiceError::Refused(QuoteRefusal::OrderNotFound))?;
        updated.invoice_id = Some(request.invoice_id);
        updated.status = OrderStatus::InvoiceIssued;
        Ok(updated.clone())
    }

    pub fn bind_payment_session(
        &mut self,
        order_id: Uuid,
        provider_branch_id: Uuid,
        account_reference: &str,
        environment: SettlementEnvironment,
        processor_session_id: &str,
    ) -> Result<OrderIntent, QuoteServiceError> {
        let order = self
            .orders
            .get(&order_id)
            .cloned()
            .ok_or(QuoteServiceError::Refused(QuoteRefusal::OrderNotFound))?;
        if matches!(order.status, OrderStatus::Cancelled | OrderStatus::Paid) {
            return Err(QuoteServiceError::Refused(QuoteRefusal::OrderNotPayable));
        }
        if provider_branch_id != order.seller_branch_id
            || order.settlement_account_reference.as_deref() != Some(account_reference)
            || order.settlement_environment != Some(environment)
        {
            return Err(QuoteServiceError::Refused(
                QuoteRefusal::PaymentAccountMismatch,
            ));
        }
        if let Some(existing) = order.processor_session_id.as_deref() {
            if existing == processor_session_id {
                return Ok(order);
            }
            return Err(QuoteServiceError::Refused(
                QuoteRefusal::PaymentSessionAlreadyBound,
            ));
        }
        let updated = self
            .orders
            .get_mut(&order_id)
            .ok_or(QuoteServiceError::Refused(QuoteRefusal::OrderNotFound))?;
        updated.processor_session_id = Some(processor_session_id.to_string());
        updated.status = OrderStatus::AwaitingPayment;
        Ok(updated.clone())
    }

    pub fn cancel_order(&mut self, order_id: Uuid) -> Result<OrderIntent, QuoteServiceError> {
        let order = self
            .orders
            .get_mut(&order_id)
            .ok_or(QuoteServiceError::Refused(QuoteRefusal::OrderNotFound))?;
        if order.status == OrderStatus::Paid {
            return Err(QuoteServiceError::Refused(QuoteRefusal::OrderNotPayable));
        }
        order.status = OrderStatus::Cancelled;
        Ok(order.clone())
    }

    pub fn get_order(&self, order_id: Uuid) -> Option<&OrderIntent> {
        self.orders.get(&order_id)
    }

    /// Restore one immutable quote revision loaded from durable PostgreSQL.
    /// The highest revision wins as the current quote; history is preserved.
    pub fn restore_quote(&mut self, quote: QuoteSnapshot) {
        let key = (quote.quote_id, quote.quote_revision);
        self.history.entry(key).or_insert_with(|| quote.clone());
        let replace = self
            .quotes
            .get(&quote.quote_id)
            .map(|current| quote.quote_revision >= current.quote_revision)
            .unwrap_or(true);
        if replace {
            self.quotes.insert(quote.quote_id, quote);
        }
    }

    /// Restore an order and its idempotency binding loaded from durable
    /// PostgreSQL. A terminal paid/cancelled in-memory row is never downgraded.
    pub fn restore_order(&mut self, order: OrderIntent) {
        let keep_existing = self
            .orders
            .get(&order.order_id)
            .map(|existing| {
                existing.status == OrderStatus::Paid
                    || (existing.status == OrderStatus::Cancelled
                        && order.status != OrderStatus::Paid)
            })
            .unwrap_or(false);
        self.idempotency_orders
            .entry(order.idempotency_key.clone())
            .or_insert(order.order_id);
        if !keep_existing {
            self.orders.insert(order.order_id, order);
        }
    }

    /// Mark the durable order paid after verified settlement. Accepts the
    /// seller quote/invoice/session tuple so a webhook cannot pay another order.
    pub fn mark_order_paid(
        &mut self,
        quote_id: Uuid,
        invoice_id: Uuid,
        processor_session_id: &str,
    ) -> Option<OrderIntent> {
        let order = self.orders.values_mut().find(|order| {
            order.quote_id == quote_id
                && order.invoice_id == Some(invoice_id)
                && order.processor_session_id.as_deref() == Some(processor_session_id)
        })?;
        if order.status != OrderStatus::Cancelled {
            order.status = OrderStatus::Paid;
        }
        Some(order.clone())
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

fn order_status_str(status: OrderStatus) -> &'static str {
    match status {
        OrderStatus::Draft => "draft",
        OrderStatus::AwaitingPayment => "awaiting_payment",
        OrderStatus::InvoiceIssued => "invoice_issued",
        OrderStatus::Paid => "paid",
        OrderStatus::Cancelled => "cancelled",
    }
}

fn transition_str(transition: CheckoutTransition) -> &'static str {
    match transition {
        CheckoutTransition::PaidCheckout => "paid_checkout",
        CheckoutTransition::TrialStart => "trial_start",
        CheckoutTransition::FreeActivation => "free_activation",
        CheckoutTransition::CustomQuote => "custom_quote",
    }
}

fn settlement_environment_str(environment: SettlementEnvironment) -> &'static str {
    match environment {
        SettlementEnvironment::Test => "test",
        SettlementEnvironment::Production => "production",
    }
}

#[derive(QueryableByName)]
struct PayloadRow {
    #[diesel(sql_type = Jsonb)]
    payload: serde_json::Value,
}

fn deserialize_payload<T: serde::de::DeserializeOwned>(
    payload: serde_json::Value,
) -> diesel::result::QueryResult<T> {
    serde_json::from_value(payload)
        .map_err(|error| diesel::result::Error::DeserializationError(Box::new(error)))
}

/// Upsert one quote revision into the durable authority table. An
/// accepted/consumed revision is immutable; only uncommitted revisions can be
/// updated (review -> accepted or review -> superseded).
pub fn persist_quote_revision(
    conn: &mut PgConnection,
    quote: &QuoteSnapshot,
) -> diesel::result::QueryResult<()> {
    let payload = serde_json::to_value(quote)
        .map_err(|error| diesel::result::Error::SerializationError(Box::new(error)))?;
    diesel::sql_query(
        "INSERT INTO cloud_quote_revisions \
         (quote_id, quote_revision, customer_account_branch_id, customer_account_org_id, \
          seller_branch_id, offer_id, offer_revision, offer_code, sku, entitlement_plan, \
          period, quantity, currency, unit_amount_minor, subtotal_minor, discount_minor, \
          tax_minor, total_minor, due_now_minor, recurring_amount_minor, trial_days, \
          terms_version, status, issued_at, valid_until, accepted_at, idempotency_key, \
          payload, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, \
                 $16, $17, $18, $19, $20, $21, $22, $23, $24, $25, $26, $27, $28, NOW(), NOW()) \
         ON CONFLICT (quote_id, quote_revision) DO UPDATE SET \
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
         WHERE cloud_quote_revisions.status IN ('draft', 'review')",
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
    .bind::<Text, _>(quote.period.as_str())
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

/// Upsert an order intent. Idempotency key, quote revision and customer/seller
/// identities are immutable; only lifecycle fields progress until paid.
pub fn persist_order(
    conn: &mut PgConnection,
    order: &OrderIntent,
) -> diesel::result::QueryResult<()> {
    let payload = serde_json::to_value(order)
        .map_err(|error| diesel::result::Error::SerializationError(Box::new(error)))?;
    diesel::sql_query(
        "INSERT INTO cloud_orders \
         (order_id, idempotency_key, quote_id, quote_revision, \
          customer_account_branch_id, customer_account_org_id, seller_branch_id, \
          offer_id, offer_revision, currency, total_minor, due_now_minor, \
          transition, status, invoice_id, processor_session_id, \
          settlement_account_reference, settlement_environment, accepted_at, \
          created_at, payload, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, \
                 $15, $16, $17, $18, $19, $20, $21, NOW()) \
         ON CONFLICT (order_id) DO UPDATE SET \
            status = EXCLUDED.status, \
            invoice_id = EXCLUDED.invoice_id, \
            processor_session_id = EXCLUDED.processor_session_id, \
            settlement_account_reference = EXCLUDED.settlement_account_reference, \
            settlement_environment = EXCLUDED.settlement_environment, \
            payload = EXCLUDED.payload, \
            updated_at = NOW() \
         WHERE cloud_orders.status <> 'paid' \
           AND cloud_orders.quote_id = EXCLUDED.quote_id \
           AND cloud_orders.idempotency_key = EXCLUDED.idempotency_key",
    )
    .bind::<SqlUuid, _>(order.order_id)
    .bind::<Text, _>(&order.idempotency_key)
    .bind::<SqlUuid, _>(order.quote_id)
    .bind::<Int4, _>(order.quote_revision as i32)
    .bind::<SqlUuid, _>(order.customer_account_branch_id)
    .bind::<SqlUuid, _>(order.customer_account_org_id)
    .bind::<SqlUuid, _>(order.seller_branch_id)
    .bind::<SqlUuid, _>(order.offer_id)
    .bind::<BigInt, _>(order.offer_revision as i64)
    .bind::<Text, _>(normalize_currency(&order.currency))
    .bind::<BigInt, _>(order.total_minor)
    .bind::<BigInt, _>(order.due_now_minor)
    .bind::<Text, _>(transition_str(order.transition))
    .bind::<Text, _>(order_status_str(order.status))
    .bind::<Nullable<SqlUuid>, _>(order.invoice_id)
    .bind::<Nullable<Text>, _>(order.processor_session_id.as_deref())
    .bind::<Nullable<Text>, _>(order.settlement_account_reference.as_deref())
    .bind::<Nullable<Text>, _>(
        order.settlement_environment.map(settlement_environment_str),
    )
    .bind::<Timestamptz, _>(order.accepted_at)
    .bind::<Timestamptz, _>(order.created_at)
    .bind::<Jsonb, _>(payload)
    .execute(conn)?;
    Ok(())
}

/// Persist the accepted quote revision and its order atomically.
pub fn persist_confirmation(
    conn: &mut PgConnection,
    quote: &QuoteSnapshot,
    order: &OrderIntent,
) -> diesel::result::QueryResult<()> {
    conn.transaction::<(), diesel::result::Error, _>(|conn| {
        persist_quote_revision(conn, quote)?;
        persist_order(conn, order)?;
        Ok(())
    })
}

/// Load all durable revisions for a quote in ascending revision order. Legacy
/// snapshots stored by #4235 are honoured when no authority rows exist yet.
pub fn load_quote_history(
    conn: &mut PgConnection,
    quote_id: Uuid,
) -> diesel::result::QueryResult<Vec<QuoteSnapshot>> {
    let rows = diesel::sql_query(
        "SELECT payload FROM cloud_quote_revisions \
         WHERE quote_id = $1 ORDER BY quote_revision ASC",
    )
    .bind::<SqlUuid, _>(quote_id)
    .load::<PayloadRow>(conn)?;
    let mut revisions = rows
        .into_iter()
        .map(|row| deserialize_payload::<QuoteSnapshot>(row.payload))
        .collect::<diesel::result::QueryResult<Vec<_>>>()?;
    if revisions.is_empty() {
        if let Some(legacy) = botbilling::plans::load_quote_snapshot(conn, quote_id)? {
            revisions.push(legacy);
        }
    }
    Ok(revisions)
}

pub fn load_quote_revision(
    conn: &mut PgConnection,
    quote_id: Uuid,
    quote_revision: u32,
) -> diesel::result::QueryResult<Option<QuoteSnapshot>> {
    let row = diesel::sql_query(
        "SELECT payload FROM cloud_quote_revisions \
         WHERE quote_id = $1 AND quote_revision = $2 LIMIT 1",
    )
    .bind::<SqlUuid, _>(quote_id)
    .bind::<Int4, _>(quote_revision as i32)
    .get_result::<PayloadRow>(conn)
    .optional()?;
    row.map(|row| deserialize_payload(row.payload)).transpose()
}

pub fn load_order(
    conn: &mut PgConnection,
    order_id: Uuid,
) -> diesel::result::QueryResult<Option<OrderIntent>> {
    let row = diesel::sql_query(
        "SELECT payload FROM cloud_orders WHERE order_id = $1 LIMIT 1",
    )
    .bind::<SqlUuid, _>(order_id)
    .get_result::<PayloadRow>(conn)
    .optional()?;
    row.map(|row| deserialize_payload(row.payload)).transpose()
}

pub fn load_order_by_idempotency_key(
    conn: &mut PgConnection,
    idempotency_key: &str,
) -> diesel::result::QueryResult<Option<OrderIntent>> {
    let row = diesel::sql_query(
        "SELECT payload FROM cloud_orders WHERE idempotency_key = $1 LIMIT 1",
    )
    .bind::<Text, _>(idempotency_key)
    .get_result::<PayloadRow>(conn)
    .optional()?;
    row.map(|row| deserialize_payload(row.payload)).transpose()
}

/// Mark the matching durable order paid after verified settlement. The
/// quote/invoice/session tuple is required so a callback cannot settle a
/// different order for the same quote.
pub fn persist_order_paid(
    conn: &mut PgConnection,
    quote_id: Uuid,
    invoice_id: Uuid,
    processor_session_id: &str,
) -> diesel::result::QueryResult<usize> {
    diesel::sql_query(
        "UPDATE cloud_orders \
            SET status = 'paid', \
                payload = jsonb_set(payload, '{status}', '\"paid\"'::jsonb), \
                updated_at = NOW() \
          WHERE quote_id = $1 AND invoice_id = $2 \
            AND processor_session_id = $3 AND status <> 'cancelled'",
    )
    .bind::<SqlUuid, _>(quote_id)
    .bind::<SqlUuid, _>(invoice_id)
    .bind::<Text, _>(processor_session_id)
    .execute(conn)
}

#[cfg(test)]
#[path = "quote_service_tests.rs"]
mod quote_service_tests;
