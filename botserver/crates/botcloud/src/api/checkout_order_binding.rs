//! Typed order/quote/seller/payment-account/invoice binding for #4233.
//!
//! Every input comes from server-controlled rows or verified processor
//! metadata. A mismatch is a typed refusal, never a silent transition.

use botbilling::commerce::{normalize_currency, QuoteStatus};
use chrono::{DateTime, Utc};
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum OrderBindingRefusal {
    SessionIdMismatch,
    UnsupportedSessionMode,
    MissingInvoiceMetadata,
    MalformedInvoiceMetadata,
    InvoiceMetadataMismatch,
    MissingQuoteMetadata,
    MalformedQuoteMetadata,
    QuoteMetadataMismatch,
    MissingQuoteRevisionMetadata,
    MalformedQuoteRevisionMetadata,
    QuoteRevisionMetadataMismatch,
    MissingOfferRevisionMetadata,
    MalformedOfferRevisionMetadata,
    OfferRevisionMetadataMismatch,
    MissingSellerMetadata,
    MissingOrderMetadata,
    MalformedOrderMetadata,
    OrderMetadataMismatch,
    MalformedSellerMetadata,
    SellerMetadataMismatch,
    SessionCustomerUnmapped,
    SessionCustomerMismatch,
    MissingAuthenticatedTenant,
    CustomerAccountMismatch,
    CustomerOrgMismatch,
    QuoteNotAccepted,
    QuoteExpired,
    TermsVersionChanged,
    OrderQuoteMismatch,
    OrderQuoteRevisionMismatch,
    OrderOfferIdMismatch,
    OrderOfferRevisionMismatch,
    OrderSellerMismatch,
    OrderCurrencyMismatch,
    OrderTotalMismatch,
    OrderDueNowMismatch,
    InvoiceOrderMismatch,
    InvoiceIssuerMismatch,
    InvoiceCustomerBranchMismatch,
    InvoiceCustomerOrgMismatch,
    InvoiceOfferIdMismatch,
    InvoiceOfferRevisionMismatch,
    InvoiceCurrencyMismatch,
    InvoiceTotalMismatch,
    InvoiceAmountDueMismatch,
    PaymentAccountProviderMismatch,
    PaymentAccountReferenceMissing,
    PaymentAccountReferenceMismatch,
    PaymentEnvironmentMismatch,
    PaymentCustomerMappingScopeMismatch,
    ProcessorCurrencyMismatch,
    ProcessorAmountMismatch,
    ProcessorPriceMissing,
    ProcessorPriceMappingMismatch,
    ProcessorPriceRevisionMismatch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OrderCheckoutBinding<'a> {
    pub requested_session_id: &'a str,
    pub verified_session_id: &'a str,
    pub session_mode: &'a str,
    pub metadata: &'a HashMap<String, String>,
    pub requested_invoice_id: Uuid,
    pub requested_quote_id: Uuid,
    pub requested_quote_revision: u32,
    pub session_customer: Option<&'a str>,
    pub mapped_customer: Option<&'a str>,
    pub mapped_customer_branch_id: Option<Uuid>,
    pub mapped_customer_environment: &'a str,
    pub authenticated_branch_id: Option<Uuid>,
    pub authenticated_org_id: Uuid,
    pub quote_customer_account_branch_id: Uuid,
    pub quote_customer_account_org_id: Uuid,
    pub quote_seller_branch_id: Uuid,
    pub quote_offer_id: Uuid,
    pub quote_offer_revision: u64,
    pub quote_revision: u32,
    pub quote_status: QuoteStatus,
    pub quote_valid_until: DateTime<Utc>,
    pub quote_currency: &'a str,
    pub quote_total_minor: i64,
    pub quote_due_now_minor: i64,
    pub quote_terms_version: &'a str,
    pub current_terms_version: &'a str,
    pub order_id: Uuid,
    pub order_quote_id: Uuid,
    pub order_quote_revision: u32,
    pub order_offer_id: Uuid,
    pub order_offer_revision: u64,
    pub order_seller_branch_id: Uuid,
    pub order_currency: &'a str,
    pub order_total_minor: i64,
    pub order_due_now_minor: i64,
    pub invoice_id: Uuid,
    pub invoice_order_id: Uuid,
    pub invoice_issuer_branch_id: Uuid,
    pub invoice_customer_branch_id: Uuid,
    pub invoice_customer_org_id: Uuid,
    pub invoice_offer_id: Uuid,
    pub invoice_offer_revision: u64,
    pub invoice_currency: &'a str,
    pub invoice_total_minor: i64,
    pub invoice_amount_due_minor: i64,
    pub payment_account_provider_branch_id: Uuid,
    pub payment_account_reference: &'a str,
    pub payment_account_environment: &'a str,
    pub expected_environment: &'a str,
    pub settlement_account_reference: &'a str,
    pub processor_amount_minor: i64,
    pub processor_currency: &'a str,
    pub processor_price_id: Option<&'a str>,
    pub mapped_processor_price_id: Option<&'a str>,
    pub mapped_processor_price_provider_branch_id: Option<Uuid>,
    pub mapped_processor_price_account_reference: Option<&'a str>,
    pub mapped_processor_price_environment: Option<&'a str>,
    pub mapped_processor_price_offer_revision: Option<u64>,
    pub now: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BoundOrder {
    pub order_id: Uuid,
    pub invoice_id: Uuid,
    pub quote_id: Uuid,
    pub quote_revision: u32,
    pub offer_id: Uuid,
    pub offer_revision: u64,
    pub seller_branch_id: Uuid,
    pub customer_account_branch_id: Uuid,
    pub currency: String,
    pub total_minor: i64,
    pub due_now_minor: i64,
    pub payment_account_reference: String,
    pub environment: String,
}

fn metadata_value<'a>(
    metadata: &'a HashMap<String, String>,
    key: &str,
) -> Option<&'a str> {
    metadata.get(key).map(String::as_str)
}

pub(crate) fn verify_order_checkout(
    binding: &OrderCheckoutBinding<'_>,
) -> Result<BoundOrder, OrderBindingRefusal> {
    if binding.requested_session_id != binding.verified_session_id {
        return Err(OrderBindingRefusal::SessionIdMismatch);
    }
    if !matches!(binding.session_mode, "subscription" | "payment") {
        return Err(OrderBindingRefusal::UnsupportedSessionMode);
    }

    let raw_invoice = metadata_value(binding.metadata, "invoice_id")
        .ok_or(OrderBindingRefusal::MissingInvoiceMetadata)?;
    let invoice_id = Uuid::parse_str(raw_invoice)
        .map_err(|_| OrderBindingRefusal::MalformedInvoiceMetadata)?;
    if invoice_id != binding.requested_invoice_id || invoice_id != binding.invoice_id {
        return Err(OrderBindingRefusal::InvoiceMetadataMismatch);
    }
    let raw_quote = metadata_value(binding.metadata, "quote_id")
        .ok_or(OrderBindingRefusal::MissingQuoteMetadata)?;
    let quote_id =
        Uuid::parse_str(raw_quote).map_err(|_| OrderBindingRefusal::MalformedQuoteMetadata)?;
    if quote_id != binding.requested_quote_id {
        return Err(OrderBindingRefusal::QuoteMetadataMismatch);
    }
    let raw_quote_revision = metadata_value(binding.metadata, "quote_revision")
        .ok_or(OrderBindingRefusal::MissingQuoteRevisionMetadata)?;
    let quote_revision = raw_quote_revision
        .parse::<u32>()
        .map_err(|_| OrderBindingRefusal::MalformedQuoteRevisionMetadata)?;
    if quote_revision != binding.requested_quote_revision
        || quote_revision != binding.quote_revision
    {
        return Err(OrderBindingRefusal::QuoteRevisionMetadataMismatch);
    }
    let raw_offer_revision = metadata_value(binding.metadata, "offer_revision")
        .ok_or(OrderBindingRefusal::MissingOfferRevisionMetadata)?;
    let offer_revision = raw_offer_revision
        .parse::<u64>()
        .map_err(|_| OrderBindingRefusal::MalformedOfferRevisionMetadata)?;
    if offer_revision != binding.quote_offer_revision {
        return Err(OrderBindingRefusal::OfferRevisionMetadataMismatch);
    }
    let raw_seller = metadata_value(binding.metadata, "seller_branch_id")
        .ok_or(OrderBindingRefusal::MissingSellerMetadata)?;
    let seller = Uuid::parse_str(raw_seller)
        .map_err(|_| OrderBindingRefusal::MalformedSellerMetadata)?;
    if seller != binding.quote_seller_branch_id {
        return Err(OrderBindingRefusal::SellerMetadataMismatch);
    }
    let raw_order = metadata_value(binding.metadata, "order_id")
        .ok_or(OrderBindingRefusal::MissingOrderMetadata)?;
    let metadata_order = Uuid::parse_str(raw_order)
        .map_err(|_| OrderBindingRefusal::MalformedOrderMetadata)?;
    if metadata_order != binding.order_id {
        return Err(OrderBindingRefusal::OrderMetadataMismatch);
    }

    match (binding.session_customer, binding.mapped_customer) {
        (Some(session), Some(mapped)) => {
            if session != mapped {
                return Err(OrderBindingRefusal::SessionCustomerMismatch);
            }
        }
        _ => return Err(OrderBindingRefusal::SessionCustomerUnmapped),
    }
    if binding.mapped_customer_branch_id != Some(binding.quote_customer_account_branch_id) {
        return Err(OrderBindingRefusal::PaymentCustomerMappingScopeMismatch);
    }
    if binding.mapped_customer_environment != binding.expected_environment {
        return Err(OrderBindingRefusal::PaymentCustomerMappingScopeMismatch);
    }
    let authenticated = binding
        .authenticated_branch_id
        .ok_or(OrderBindingRefusal::MissingAuthenticatedTenant)?;
    if authenticated != binding.quote_customer_account_branch_id {
        return Err(OrderBindingRefusal::CustomerAccountMismatch);
    }
    if binding.authenticated_org_id != binding.quote_customer_account_org_id {
        return Err(OrderBindingRefusal::CustomerOrgMismatch);
    }
    if binding.quote_status != QuoteStatus::Accepted {
        return Err(OrderBindingRefusal::QuoteNotAccepted);
    }
    if binding.now > binding.quote_valid_until {
        return Err(OrderBindingRefusal::QuoteExpired);
    }
    if binding.quote_terms_version != binding.current_terms_version {
        return Err(OrderBindingRefusal::TermsVersionChanged);
    }

    if binding.order_quote_id != binding.quote_id() {
        return Err(OrderBindingRefusal::OrderQuoteMismatch);
    }
    if binding.order_quote_revision != binding.quote_revision
        || binding.order_quote_revision != binding.requested_quote_revision
    {
        return Err(OrderBindingRefusal::OrderQuoteRevisionMismatch);
    }
    if binding.order_offer_id != binding.quote_offer_id {
        return Err(OrderBindingRefusal::OrderOfferIdMismatch);
    }
    if binding.order_offer_revision != binding.quote_offer_revision {
        return Err(OrderBindingRefusal::OrderOfferRevisionMismatch);
    }
    if binding.order_seller_branch_id != binding.quote_seller_branch_id {
        return Err(OrderBindingRefusal::OrderSellerMismatch);
    }
    let quote_currency = normalize_currency(binding.quote_currency);
    if normalize_currency(binding.order_currency) != quote_currency {
        return Err(OrderBindingRefusal::OrderCurrencyMismatch);
    }
    if binding.order_total_minor != binding.quote_total_minor {
        return Err(OrderBindingRefusal::OrderTotalMismatch);
    }
    if binding.order_due_now_minor != binding.quote_due_now_minor {
        return Err(OrderBindingRefusal::OrderDueNowMismatch);
    }

    if binding.invoice_order_id != binding.order_id {
        return Err(OrderBindingRefusal::InvoiceOrderMismatch);
    }
    if binding.invoice_issuer_branch_id != binding.quote_seller_branch_id {
        return Err(OrderBindingRefusal::InvoiceIssuerMismatch);
    }
    if binding.invoice_customer_branch_id != binding.quote_customer_account_branch_id {
        return Err(OrderBindingRefusal::InvoiceCustomerBranchMismatch);
    }
    if binding.invoice_customer_org_id != binding.quote_customer_account_org_id {
        return Err(OrderBindingRefusal::InvoiceCustomerOrgMismatch);
    }
    if binding.invoice_offer_id != binding.quote_offer_id {
        return Err(OrderBindingRefusal::InvoiceOfferIdMismatch);
    }
    if binding.invoice_offer_revision != binding.quote_offer_revision {
        return Err(OrderBindingRefusal::InvoiceOfferRevisionMismatch);
    }
    if normalize_currency(binding.invoice_currency) != quote_currency {
        return Err(OrderBindingRefusal::InvoiceCurrencyMismatch);
    }
    if binding.invoice_total_minor != binding.quote_total_minor {
        return Err(OrderBindingRefusal::InvoiceTotalMismatch);
    }
    if binding.invoice_amount_due_minor != binding.quote_due_now_minor {
        return Err(OrderBindingRefusal::InvoiceAmountDueMismatch);
    }

    if binding.payment_account_provider_branch_id != binding.quote_seller_branch_id {
        return Err(OrderBindingRefusal::PaymentAccountProviderMismatch);
    }
    if binding.payment_account_reference.trim().is_empty() {
        return Err(OrderBindingRefusal::PaymentAccountReferenceMissing);
    }
    if binding.payment_account_reference != binding.settlement_account_reference {
        return Err(OrderBindingRefusal::PaymentAccountReferenceMismatch);
    }
    if binding.payment_account_environment != binding.expected_environment {
        return Err(OrderBindingRefusal::PaymentEnvironmentMismatch);
    }
    if normalize_currency(binding.processor_currency) != quote_currency {
        return Err(OrderBindingRefusal::ProcessorCurrencyMismatch);
    }
    if binding.processor_amount_minor != binding.quote_due_now_minor {
        return Err(OrderBindingRefusal::ProcessorAmountMismatch);
    }
    let processor_price = binding
        .processor_price_id
        .filter(|id| !id.trim().is_empty())
        .ok_or(OrderBindingRefusal::ProcessorPriceMissing)?;
    if binding.mapped_processor_price_id != Some(processor_price) {
        return Err(OrderBindingRefusal::ProcessorPriceMappingMismatch);
    }
    if binding.mapped_processor_price_provider_branch_id
        != Some(binding.quote_seller_branch_id)
        || binding.mapped_processor_price_account_reference
            != Some(binding.settlement_account_reference)
        || binding.mapped_processor_price_environment != Some(binding.expected_environment)
    {
        return Err(OrderBindingRefusal::ProcessorPriceMappingMismatch);
    }
    if binding.mapped_processor_price_offer_revision != Some(binding.quote_offer_revision) {
        return Err(OrderBindingRefusal::ProcessorPriceRevisionMismatch);
    }

    Ok(BoundOrder {
        order_id: binding.order_id,
        invoice_id,
        quote_id,
        quote_revision,
        offer_id: binding.quote_offer_id,
        offer_revision,
        seller_branch_id: binding.quote_seller_branch_id,
        customer_account_branch_id: binding.quote_customer_account_branch_id,
        currency: quote_currency,
        total_minor: binding.quote_total_minor,
        due_now_minor: binding.quote_due_now_minor,
        payment_account_reference: binding.payment_account_reference.to_string(),
        environment: binding.expected_environment.to_string(),
    })
}

impl OrderCheckoutBinding<'_> {
    fn quote_id(&self) -> Uuid {
        self.requested_quote_id
    }
}

#[cfg(test)]
#[path = "checkout_order_binding_tests.rs"]
mod tests;
