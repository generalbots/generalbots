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

#[derive(Debug, Default)]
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
}

#[cfg(test)]
#[path = "quote_service_tests.rs"]
mod quote_service_tests;
