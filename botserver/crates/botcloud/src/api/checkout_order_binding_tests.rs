use super::*;
use chrono::{TimeZone, Utc};

fn id(byte: u8) -> Uuid {
    Uuid::from_bytes([byte; 16])
}

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 16, 12, 0, 0)
        .single()
        .expect("valid timestamp")
}

fn metadata() -> HashMap<String, String> {
    HashMap::from([
        ("invoice_id".to_string(), id(20).to_string()),
        ("quote_id".to_string(), id(10).to_string()),
        ("quote_revision".to_string(), "2".to_string()),
        ("offer_revision".to_string(), "5".to_string()),
        ("seller_branch_id".to_string(), id(1).to_string()),
        ("order_id".to_string(), id(30).to_string()),
    ])
}

fn valid<'a>(metadata: &'a HashMap<String, String>) -> OrderCheckoutBinding<'a> {
    OrderCheckoutBinding {
        requested_session_id: "cs_1",
        verified_session_id: "cs_1",
        session_mode: "subscription",
        metadata,
        requested_invoice_id: id(20),
        requested_quote_id: id(10),
        requested_quote_revision: 2,
        session_customer: Some("cus_customer"),
        mapped_customer: Some("cus_customer"),
        mapped_customer_branch_id: Some(id(9)),
        mapped_customer_environment: "test",
        authenticated_branch_id: Some(id(9)),
        authenticated_org_id: id(8),
        quote_customer_account_branch_id: id(9),
        quote_customer_account_org_id: id(8),
        quote_seller_branch_id: id(1),
        quote_offer_id: id(5),
        quote_offer_revision: 5,
        quote_revision: 2,
        quote_status: QuoteStatus::Accepted,
        quote_valid_until: now() + chrono::Duration::minutes(20),
        quote_currency: "usd",
        quote_total_minor: 429,
        quote_due_now_minor: 429,
        quote_terms_version: "terms-1",
        current_terms_version: "terms-1",
        order_id: id(30),
        order_quote_id: id(10),
        order_quote_revision: 2,
        order_offer_id: id(5),
        order_offer_revision: 5,
        order_seller_branch_id: id(1),
        order_currency: "USD",
        order_total_minor: 429,
        order_due_now_minor: 429,
        invoice_id: id(20),
        invoice_order_id: id(30),
        invoice_issuer_branch_id: id(1),
        invoice_customer_branch_id: id(9),
        invoice_customer_org_id: id(8),
        invoice_offer_id: id(5),
        invoice_offer_revision: 5,
        invoice_currency: "USD",
        invoice_total_minor: 429,
        invoice_amount_due_minor: 429,
        payment_account_provider_branch_id: id(1),
        payment_account_reference: "acct_a",
        payment_account_environment: "test",
        expected_environment: "test",
        settlement_account_reference: "acct_a",
        processor_amount_minor: 429,
        processor_currency: "USD",
        processor_price_id: Some("price_a_v5"),
        mapped_processor_price_id: Some("price_a_v5"),
        mapped_processor_price_provider_branch_id: Some(id(1)),
        mapped_processor_price_account_reference: Some("acct_a"),
        mapped_processor_price_environment: Some("test"),
        mapped_processor_price_offer_revision: Some(5),
        now: now(),
    }
}

#[test]
fn accepted_quote_seller_payment_account_and_invoice_bind_together() {
    let meta = metadata();
    let bound = verify_order_checkout(&valid(&meta)).expect("valid binding");
    assert_eq!(bound.invoice_id, id(20));
    assert_eq!(bound.quote_id, id(10));
    assert_eq!(bound.offer_revision, 5);
    assert_eq!(bound.seller_branch_id, id(1));
    assert_eq!(bound.customer_account_branch_id, id(9));
    assert_eq!(bound.currency, "USD");
    assert_eq!(bound.total_minor, 429);
    assert_eq!(bound.payment_account_reference, "acct_a");
}

#[test]
fn metadata_and_session_mismatches_are_typed() {
    let base_meta = metadata();
    let mut missing = base_meta.clone();
    missing.remove("invoice_id");
    assert_eq!(
        verify_order_checkout(&valid(&missing)),
        Err(OrderBindingRefusal::MissingInvoiceMetadata)
    );
    let mut malformed = base_meta.clone();
    malformed.insert("quote_revision".into(), "x".into());
    assert_eq!(
        verify_order_checkout(&valid(&malformed)),
        Err(OrderBindingRefusal::MalformedQuoteRevisionMetadata)
    );
    let mut wrong_quote = base_meta.clone();
    wrong_quote.insert("quote_id".into(), id(99).to_string());
    assert_eq!(
        verify_order_checkout(&valid(&wrong_quote)),
        Err(OrderBindingRefusal::QuoteMetadataMismatch)
    );

    let mut binding = valid(&base_meta);
    binding.verified_session_id = "cs_other";
    assert_eq!(
        verify_order_checkout(&binding),
        Err(OrderBindingRefusal::SessionIdMismatch)
    );
    let mut wrong_order = base_meta.clone();
    wrong_order.insert("order_id".into(), id(99).to_string());
    assert_eq!(
        verify_order_checkout(&valid(&wrong_order)),
        Err(OrderBindingRefusal::OrderMetadataMismatch)
    );
    let mut binding = valid(&base_meta);
    binding.session_mode = "setup";
    assert_eq!(
        verify_order_checkout(&binding),
        Err(OrderBindingRefusal::UnsupportedSessionMode)
    );
    let mut binding = valid(&base_meta);
    binding.order_quote_revision = 1;
    assert_eq!(
        verify_order_checkout(&binding),
        Err(OrderBindingRefusal::OrderQuoteRevisionMismatch)
    );
    let mut binding = valid(&base_meta);
    binding.order_quote_id = id(99);
    assert_eq!(
        verify_order_checkout(&binding),
        Err(OrderBindingRefusal::OrderQuoteMismatch)
    );
}

#[test]
fn quote_state_expiry_terms_and_account_are_enforced() {
    let meta = metadata();
    let mut binding = valid(&meta);
    binding.quote_status = QuoteStatus::Review;
    assert_eq!(
        verify_order_checkout(&binding),
        Err(OrderBindingRefusal::QuoteNotAccepted)
    );

    let mut binding = valid(&meta);
    binding.now = now() + chrono::Duration::minutes(21);
    assert_eq!(
        verify_order_checkout(&binding),
        Err(OrderBindingRefusal::QuoteExpired)
    );

    let mut binding = valid(&meta);
    binding.current_terms_version = "terms-2";
    assert_eq!(
        verify_order_checkout(&binding),
        Err(OrderBindingRefusal::TermsVersionChanged)
    );

    let mut binding = valid(&meta);
    binding.authenticated_branch_id = Some(id(99));
    assert_eq!(
        verify_order_checkout(&binding),
        Err(OrderBindingRefusal::CustomerAccountMismatch)
    );

    let mut binding = valid(&meta);
    binding.session_customer = Some("cus_other");
    assert_eq!(
        verify_order_checkout(&binding),
        Err(OrderBindingRefusal::SessionCustomerMismatch)
    );
}

#[test]
fn seller_invoice_and_offer_revision_mismatches_are_typed() {
    let meta = metadata();
    let mut binding = valid(&meta);
    binding.invoice_issuer_branch_id = id(2);
    assert_eq!(
        verify_order_checkout(&binding),
        Err(OrderBindingRefusal::InvoiceIssuerMismatch)
    );

    let mut binding = valid(&meta);
    binding.invoice_customer_branch_id = id(8);
    assert_eq!(
        verify_order_checkout(&binding),
        Err(OrderBindingRefusal::InvoiceCustomerBranchMismatch)
    );

    let mut binding = valid(&meta);
    binding.invoice_offer_revision = 4;
    assert_eq!(
        verify_order_checkout(&binding),
        Err(OrderBindingRefusal::InvoiceOfferRevisionMismatch)
    );

    let mut binding = valid(&meta);
    binding.invoice_total_minor = 430;
    assert_eq!(
        verify_order_checkout(&binding),
        Err(OrderBindingRefusal::InvoiceTotalMismatch)
    );

    let mut binding = valid(&meta);
    binding.order_seller_branch_id = id(2);
    assert_eq!(
        verify_order_checkout(&binding),
        Err(OrderBindingRefusal::OrderSellerMismatch)
    );
}

#[test]
fn payment_account_environment_processor_price_and_customer_scope_are_enforced() {
    let meta = metadata();
    let mut binding = valid(&meta);
    binding.payment_account_provider_branch_id = id(2);
    assert_eq!(
        verify_order_checkout(&binding),
        Err(OrderBindingRefusal::PaymentAccountProviderMismatch)
    );

    let mut binding = valid(&meta);
    binding.payment_account_reference = "acct_b";
    assert_eq!(
        verify_order_checkout(&binding),
        Err(OrderBindingRefusal::PaymentAccountReferenceMismatch)
    );

    let mut binding = valid(&meta);
    binding.payment_account_environment = "production";
    assert_eq!(
        verify_order_checkout(&binding),
        Err(OrderBindingRefusal::PaymentEnvironmentMismatch)
    );

    let mut binding = valid(&meta);
    binding.processor_amount_minor = 399;
    assert_eq!(
        verify_order_checkout(&binding),
        Err(OrderBindingRefusal::ProcessorAmountMismatch)
    );

    let mut binding = valid(&meta);
    binding.mapped_processor_price_offer_revision = Some(4);
    assert_eq!(
        verify_order_checkout(&binding),
        Err(OrderBindingRefusal::ProcessorPriceRevisionMismatch)
    );

    let mut binding = valid(&meta);
    binding.mapped_processor_price_account_reference = Some("acct_b");
    assert_eq!(
        verify_order_checkout(&binding),
        Err(OrderBindingRefusal::ProcessorPriceMappingMismatch)
    );

    let mut binding = valid(&meta);
    binding.processor_price_id = None;
    assert_eq!(
        verify_order_checkout(&binding),
        Err(OrderBindingRefusal::ProcessorPriceMissing)
    );

    let mut binding = valid(&meta);
    binding.mapped_customer_branch_id = Some(id(99));
    assert_eq!(
        verify_order_checkout(&binding),
        Err(OrderBindingRefusal::PaymentCustomerMappingScopeMismatch)
    );
}
