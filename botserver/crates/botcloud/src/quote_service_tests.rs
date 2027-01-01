use super::*;
use crate::settlement::{
    MerchantOfRecord, ProcessorPriceMapping, SettlementEnvironment, SettlementProfile,
    SettlementRefusal,
};
use botbilling::commerce::{
    compute_quote, BillingPeriod, FulfillmentMode, PublishedOfferRevision, QuoteAddon, QuoteInput,
    QuoteSnapshot, QuoteStatus, ResolvedOffer, TaxStatus, TrialPolicy,
};
use bigdecimal::BigDecimal;
use chrono::{TimeZone, Utc};
use std::str::FromStr;

fn dec(text: &str) -> BigDecimal {
    BigDecimal::from_str(text).expect("valid decimal")
}

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 16, 12, 0, 0)
        .single()
        .expect("valid timestamp")
}

fn seller() -> Uuid {
    Uuid::from_bytes([1; 16])
}

fn account() -> Uuid {
    Uuid::from_bytes([9; 16])
}

fn revision(price: &str, plan: &str, trial_days: u32) -> PublishedOfferRevision {
    PublishedOfferRevision {
        id: Uuid::from_bytes([4; 16]),
        offer_id: Uuid::from_bytes([5; 16]),
        seller_branch_id: seller(),
        offer_code: "shared-a".into(),
        revision: 2,
        published_at: now() - chrono::Duration::days(2),
        public_name: "Shared".into(),
        public_benefits: vec!["chat".into()],
        sku: "shared".into(),
        product_id: Uuid::from_bytes([6; 16]),
        price_list_id: Uuid::from_bytes([7; 16]),
        price_list_item_id: Uuid::from_bytes([8; 16]),
        entitlement_plan: plan.into(),
        period: BillingPeriod::Monthly,
        currency: "USD".into(),
        unit_price: Some(dec(price)),
        min_quantity: 1,
        effective_from: now() - chrono::Duration::days(10),
        effective_until: Some(now() + chrono::Duration::days(300)),
        trial: TrialPolicy {
            days: trial_days,
            requires_payment_method: false,
        },
        included_allowances: vec![],
        allowed_addons: vec!["storage_50gb".into()],
        fulfillment_mode: FulfillmentMode::Provisioned,
        tax_rate: dec("0.075"),
        tax_basis: "exclusive".into(),
        customer_group: None,
        priority: 0,
        price_list_valid_from: Some((now() - chrono::Duration::days(10)).date_naive()),
        price_list_valid_until: Some((now() + chrono::Duration::days(300)).date_naive()),
        product_active: true,
        price_list_active: true,
    }
}

fn quote(price: &str, plan: &str, trial_days: u32, unit_minor: i64) -> QuoteSnapshot {
    quote_with_setup(price, plan, trial_days, unit_minor, 0)
}

fn quote_with_setup(price: &str, plan: &str, trial_days: u32, unit_minor: i64, setup_fee_minor: i64) -> QuoteSnapshot {
    let mut offer = revision(price, plan, trial_days);
    if setup_fee_minor > 0 {
        offer.tax_rate = dec("0");
    }
    let input = QuoteInput {
        quote_id: Uuid::new_v4(),
        quote_revision: 1,
        customer_account_branch_id: account(),
        customer_account_org_id: Uuid::from_bytes([10; 16]),
        customer_email: "buyer@example.com".into(),
        seller_branch_id: seller(),
        seller_name: "Seller A".into(),
        legal_issuer: "Seller A Ltda".into(),
        resolved: ResolvedOffer {
            revision: offer,
            unit_amount_minor: unit_minor,
        },
        quantity: 1,
        currency: "usd".into(),
        region: Some("BR".into()),
        tax_status: TaxStatus::Taxable,
        addons: Vec::<QuoteAddon>::new(),
        setup_fee_minor,
        discount_minor: 0,
        promotion_code: None,
        terms_version: "terms-1".into(),
        valid_until: now() + chrono::Duration::minutes(30),
        now: now(),
    };
    compute_quote(input).expect("quote")
}

fn profile() -> SettlementProfile {
    SettlementProfile {
        provider_branch_id: seller(),
        model: MerchantOfRecord::Provider,
        account_reference: "acct_a".into(),
        environment: SettlementEnvironment::Test,
        allowed_currencies: vec!["USD".into()],
        tax_identity: "TAX-A".into(),
        invoice_sequence: "SEL-A-INV".into(),
        commercial_setup_verified: true,
        on_behalf_agreement_ref: None,
        allocation: None,
    }
}

fn processor_price() -> ProcessorPriceMapping {
    ProcessorPriceMapping {
        provider_branch_id: seller(),
        account_reference: "acct_a".into(),
        environment: SettlementEnvironment::Test,
        offer_id: Uuid::from_bytes([5; 16]),
        offer_revision: 2,
        currency: "USD".into(),
        interval: "monthly".into(),
        processor_price_id: "price_a_shared_v2".into(),
    }
}

fn request<'a>(quote: &QuoteSnapshot, key: &'a str) -> ConfirmQuoteRequest<'a> {
    ConfirmQuoteRequest {
        quote_id: quote.quote_id,
        quote_revision: quote.quote_revision,
        expected_offer_revision: Some(quote.offer_revision),
        account_branch_id: account(),
        account_org_id: Uuid::from_bytes([10; 16]),
        idempotency_key: key,
        current_terms_version: "terms-1",
        voucher_remaining_uses: None,
        settlement_profile: None,
        processor_price: None,
        now: now(),
    }
}

fn paid_request<'a>(
    quote: &QuoteSnapshot,
    key: &'a str,
    profile: &'a SettlementProfile,
    price: &'a ProcessorPriceMapping,
) -> ConfirmQuoteRequest<'a> {
    let mut req = request(quote, key);
    req.settlement_profile = Some(profile);
    req.processor_price = Some(price);
    req
}

#[test]
fn paid_confirmation_requires_verified_settlement_and_processor_price() {
    let mut service = QuoteService::new();
    let q = service.create_quote(quote("3.99", "shared", 0, 399)).expect("quote");
    assert_eq!(
        service.confirm_quote(request(&q, "idem-1")),
        Err(QuoteServiceError::Refused(QuoteRefusal::QuoteService(
            SettlementRefusal::MissingSettlementProfile
        )))
    );
    let prof = profile();
    let mut req = request(&q, "idem-1");
    req.settlement_profile = Some(&prof);
    assert_eq!(
        service.confirm_quote(req),
        Err(QuoteServiceError::Refused(QuoteRefusal::ProcessorPriceMissing))
    );
    let mut wrong_price = processor_price();
    wrong_price.account_reference = "acct_b".into();
    assert_eq!(
        service.confirm_quote(paid_request(&q, "idem-1", &prof, &wrong_price)),
        Err(QuoteServiceError::Refused(QuoteRefusal::ProcessorPriceMismatch))
    );
}

#[test]
fn double_click_creates_one_order_and_retry_returns_existing() {
    let mut service = QuoteService::new();
    let q = service.create_quote(quote("3.99", "shared", 0, 399)).expect("quote");
    let prof = profile();
    let price = processor_price();
    let first = service
        .confirm_quote(paid_request(&q, "idem-1", &prof, &price))
        .expect("first confirmation");
    assert!(!first.existing);
    assert_eq!(first.order.status, OrderStatus::Draft);
    assert_eq!(first.order.transition, CheckoutTransition::PaidCheckout);
    assert_eq!(first.order.total_minor, 429);
    assert_eq!(first.order.due_now_minor, 429);
    assert_eq!(first.order.offer_revision, 2);
    assert_eq!(first.quote.status, QuoteStatus::Accepted);

    let second = service
        .confirm_quote(paid_request(&q, "idem-1", &prof, &price))
        .expect("retry");
    assert!(second.existing);
    assert_eq!(second.order.order_id, first.order.order_id);
    assert_eq!(service.get_order(first.order.order_id), Some(&first.order));
}

#[test]
fn expiry_terms_revision_voucher_account_and_zero_value_are_typed_refusals() {
    let mut service = QuoteService::new();
    let q = service.create_quote(quote("3.99", "shared", 0, 399)).expect("quote");

    let mut expired = request(&q, "idem-1");
    expired.now = now() + chrono::Duration::minutes(31);
    assert_eq!(
        service.confirm_quote(expired),
        Err(QuoteServiceError::Refused(QuoteRefusal::QuoteExpired))
    );

    let mut bad_terms = request(&q, "idem-1");
    bad_terms.current_terms_version = "terms-2";
    assert_eq!(
        service.confirm_quote(bad_terms),
        Err(QuoteServiceError::Refused(QuoteRefusal::TermsVersionChanged))
    );

    let mut bad_revision = request(&q, "idem-1");
    bad_revision.expected_offer_revision = Some(3);
    assert_eq!(
        service.confirm_quote(bad_revision),
        Err(QuoteServiceError::Refused(QuoteRefusal::OfferRevisionMismatch {
            expected: 3,
            actual: 2
        }))
    );

    let mut bad_account = request(&q, "idem-1");
    bad_account.account_branch_id = Uuid::new_v4();
    assert_eq!(
        service.confirm_quote(bad_account),
        Err(QuoteServiceError::Refused(QuoteRefusal::AccountMismatch))
    );

    let mut promo_q = quote("3.99", "shared", 0, 399);
    promo_q.promotion_code = Some("LAUNCH".into());
    let promo_q = service.create_quote(promo_q).expect("promo quote");
    let mut no_voucher = request(&promo_q, "idem-2");
    no_voucher.voucher_remaining_uses = Some(0);
    assert_eq!(
        service.confirm_quote(no_voucher),
        Err(QuoteServiceError::Refused(QuoteRefusal::VoucherAllowanceExhausted))
    );

    let zero_q = service.create_quote(quote("0.00", "shared", 0, 0)).expect("zero quote");
    assert_eq!(
        service.confirm_quote(request(&zero_q, "idem-3")),
        Err(QuoteServiceError::Refused(QuoteRefusal::ZeroValuePaidQuoteRefused))
    );
}

#[test]
fn free_and_trial_have_distinct_transitions() {
    let mut service = QuoteService::new();
    let free = service.create_quote(quote("0.00", "free", 0, 0)).expect("free quote");
    let free_confirm = service
        .confirm_quote(request(&free, "free-key"))
        .expect("free activation");
    assert_eq!(free_confirm.order.transition, CheckoutTransition::FreeActivation);
    assert_eq!(free_confirm.order.due_now_minor, 0);

    let trial = service
        .create_quote(quote("3.99", "shared", 14, 399))
        .expect("trial quote");
    let trial_confirm = service
        .confirm_quote(request(&trial, "trial-key"))
        .expect("trial start");
    assert_eq!(trial_confirm.order.transition, CheckoutTransition::TrialStart);
    assert_eq!(trial_confirm.order.due_now_minor, 0);
    assert_eq!(trial_confirm.order.total_minor, 429);
}

#[test]
fn price_change_before_commit_supersedes_but_accepted_quote_cannot_be_repriced() {
    let mut service = QuoteService::new();
    let old = service.create_quote(quote("3.99", "shared", 0, 399)).expect("old quote");
    let mut new_quote = quote("4.99", "shared", 0, 499);
    new_quote.quote_id = old.quote_id;
    let updated = service
        .supersede_uncommitted(old.quote_id, new_quote)
        .expect("superseded");
    assert_eq!(updated.quote_revision, 2);
    assert_eq!(updated.total_minor, 536);
    assert!(old.requires_renewed_consent_for(&updated));
    assert_eq!(service.get_quote(old.quote_id).map(|q| q.quote_revision), Some(2));

    let prof = profile();
    let price = processor_price();
    service
        .confirm_quote(paid_request(&updated, "idem-new", &prof, &price))
        .expect("accepted");
    let mut later = quote("5.99", "shared", 0, 599);
    later.quote_id = old.quote_id;
    assert_eq!(
        service.supersede_uncommitted(old.quote_id, later),
        Err(QuoteServiceError::CannotRepriceCommittedQuote)
    );
}

#[test]
fn idempotency_key_is_bound_to_account_org_and_quote_revision() {
    let mut service = QuoteService::new();
    let q = service.create_quote(quote("3.99", "shared", 0, 399)).expect("quote");
    let prof = profile();
    let price = processor_price();
    let first = service
        .confirm_quote(paid_request(&q, "idem-bound", &prof, &price))
        .expect("first confirmation");
    let mut wrong_org = paid_request(&q, "idem-bound", &prof, &price);
    wrong_org.account_org_id = Uuid::new_v4();
    assert_eq!(
        service.confirm_quote(wrong_org),
        Err(QuoteServiceError::Refused(QuoteRefusal::IdempotencyKeyReuse))
    );
    let mut wrong_revision = paid_request(&q, "idem-bound", &prof, &price);
    wrong_revision.quote_revision = 9;
    assert_eq!(
        service.confirm_quote(wrong_revision),
        Err(QuoteServiceError::Refused(QuoteRefusal::IdempotencyKeyReuse))
    );
    assert_eq!(service.get_order(first.order.order_id), Some(&first.order));
}

#[test]
fn supersede_rejects_a_quote_moved_to_another_account() {
    let mut service = QuoteService::new();
    let old = service.create_quote(quote("3.99", "shared", 0, 399)).expect("old quote");
    let mut moved = quote("4.99", "shared", 0, 499);
    moved.quote_id = old.quote_id;
    moved.customer_account_branch_id = Uuid::new_v4();
    assert_eq!(
        service.supersede_uncommitted(old.quote_id, moved),
        Err(QuoteServiceError::Refused(QuoteRefusal::AccountMismatch))
    );
    assert_eq!(
        service.get_quote(old.quote_id).map(|quote| quote.quote_revision),
        Some(1)
    );
}

#[test]
fn invoice_and_payment_binding_reject_mismatches_and_stay_idempotent() {
    let mut service = QuoteService::new();
    let q = service.create_quote(quote("3.99", "shared", 0, 399)).expect("quote");
    let prof = profile();
    let price = processor_price();
    let order = service
        .confirm_quote(paid_request(&q, "idem-1", &prof, &price))
        .expect("order")
        .order;
    let invoice_id = Uuid::new_v4();
    let attach = |invoice: Uuid, offer_rev: u64, total: i64| InvoiceAttach {
        order_id: order.order_id,
        invoice_id: invoice,
        issuer_branch_id: seller(),
        customer_branch_id: account(),
        customer_org_id: Uuid::from_bytes([10; 16]),
        offer_id: order.offer_id,
        offer_revision: offer_rev,
        currency: "usd",
        total_minor: total,
        amount_due_minor: total,
    };
    assert_eq!(
        service.attach_invoice(attach(invoice_id, 3, 429)),
        Err(QuoteServiceError::Refused(QuoteRefusal::InvoiceMismatch))
    );
    let bound = service
        .attach_invoice(attach(invoice_id, 2, 429))
        .expect("invoice bound");
    assert_eq!(bound.invoice_id, Some(invoice_id));
    let repeated = service
        .attach_invoice(attach(invoice_id, 2, 429))
        .expect("idempotent invoice");
    assert_eq!(repeated.invoice_id, Some(invoice_id));
    assert_eq!(
        service.attach_invoice(attach(invoice_id, 2, 430)),
        Err(QuoteServiceError::Refused(QuoteRefusal::InvoiceMismatch))
    );
    assert_eq!(
        service.attach_invoice(attach(Uuid::new_v4(), 2, 429)),
        Err(QuoteServiceError::Refused(QuoteRefusal::InvoiceAlreadyBound))
    );

    let wrong_account = service.bind_payment_session(
        order.order_id,
        seller(),
        "acct_b",
        SettlementEnvironment::Test,
        "cs_1",
    );
    assert_eq!(
        wrong_account,
        Err(QuoteServiceError::Refused(QuoteRefusal::PaymentAccountMismatch))
    );
    let session = service
        .bind_payment_session(
            order.order_id,
            seller(),
            "acct_a",
            SettlementEnvironment::Test,
            "cs_1",
        )
        .expect("session bound");
    assert_eq!(session.processor_session_id.as_deref(), Some("cs_1"));
    assert_eq!(session.status, OrderStatus::AwaitingPayment);
    let retry = service
        .bind_payment_session(
            order.order_id,
            seller(),
            "acct_a",
            SettlementEnvironment::Test,
            "cs_1",
        )
        .expect("idempotent session");
    assert_eq!(retry.processor_session_id.as_deref(), Some("cs_1"));
    assert_eq!(
        service.bind_payment_session(
            order.order_id,
            seller(),
            "acct_a",
            SettlementEnvironment::Test,
            "cs_2"
        ),
        Err(QuoteServiceError::Refused(
            QuoteRefusal::PaymentSessionAlreadyBound
        ))
    );
}

#[test]
#[ignore = "requires CLOUD_TEST_DATABASE_URL pointing to migrated PostgreSQL"]
fn quote_trial_collects_only_setup_and_schedules_recurring_price() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    use crate::api::checkout_settlement::{activate, matches_invoice};
    use botbilling::api_models::BillingInvoice;
    use botbilling::schema::billing_invoices as inv;
    use botbilling::stripe_integration::StripeCheckoutSession;
    use diesel::{connection::SimpleConnection, prelude::*};

    let q = quote_with_setup("3.99", "shared", 14, 399, 100);
    assert_eq!((q.total_minor, q.due_now_minor, q.recurring_amount_minor), (499, 100, 399));
    let mut db = PgConnection::establish(&std::env::var("CLOUD_TEST_DATABASE_URL")?)?;
    db.batch_execute("SET search_path TO pg_temp;
        CREATE TEMP TABLE billing_invoices (LIKE public.billing_invoices INCLUDING ALL);
        CREATE TEMP TABLE billing_recurring (LIKE public.billing_recurring INCLUDING ALL);
        CREATE TEMP TABLE billing_subscription_quote_evidence (LIKE public.billing_subscription_quote_evidence INCLUDING ALL);
        CREATE TEMP TABLE cloud_orders (LIKE public.cloud_orders INCLUDING ALL);
        INSERT INTO billing_invoices
        (org_id,branch_id,bot_id,invoice_number,customer_name,issue_date,due_date,total,amount_due,amount_paid,currency,status)
        VALUES (gen_random_uuid(),gen_random_uuid(),gen_random_uuid(),'trial','Synthetic',CURRENT_DATE,CURRENT_DATE,4.99,1,0,'USD','draft')")?;
    let invoice = inv::table.first::<BillingInvoice>(&mut db)?;
    let mut session: StripeCheckoutSession = serde_json::from_value(serde_json::json!({
        "id":"cs_trial","status":"complete","mode":"subscription","subscription":"sub_trial",
        "amount_total":499,"currency":"usd","payment_status":"paid"
    }))?;
    assert!(!matches_invoice(&session, &invoice, Some(&q)));
    session.amount_total = Some(100);
    assert!(!matches_invoice(&session, &invoice, None));
    assert_eq!(activate(&mut db, &invoice, &session, Some(&q), Utc::now())?, 1);
    assert_eq!(activate(&mut db, &invoice, &session, Some(&q), Utc::now())?, 0);
    let partial = inv::table.first::<BillingInvoice>(&mut db)?;
    assert_eq!(partial.status, "partial");
    assert!(partial.paid_at.is_none());
    assert_eq!(partial.amount_paid, bigdecimal::BigDecimal::from(1));
    assert_eq!(partial.amount_due, "3.99".parse::<bigdecimal::BigDecimal>()?);
    db.batch_execute("DO $$ BEGIN IF (SELECT count(*) FROM billing_recurring r
        JOIN billing_invoices i ON i.id=r.last_invoice_id AND r.branch_id=i.branch_id
        AND r.org_id=i.org_id AND r.bot_id=i.bot_id
        WHERE r.amount=3.99 AND r.plan_key='shared') <> 1
        THEN RAISE EXCEPTION 'recurring amount or scope mismatch'; END IF; END $$")?;
    Ok(())
}

#[test]
fn quote_setup_charge_is_separate_from_renewal_with_or_without_trial() {
    use crate::api::quote_checkout::initial_charge_for_quote;
    for days in [0, 14] {
        let mut q = quote_with_setup("3.99", "shared", days, 399, 100);
        assert_eq!(initial_charge_for_quote(&q).expect("setup"), Some((q.currency.clone(), 100)));
        q.due_now_minor += 1;
        assert!(initial_charge_for_quote(&q).is_err());
        let no_setup = quote("3.99", "shared", days, 399);
        assert_eq!(initial_charge_for_quote(&no_setup).expect("no setup"), None);
    }
}

#[test]
fn durable_restore_keeps_highest_revision_and_final_order_state() {
    let mut source = QuoteService::new();
    let old = source
        .create_quote(quote("3.99", "shared", 0, 399))
        .expect("old quote");
    let mut next = quote("4.99", "shared", 0, 499);
    next.quote_id = old.quote_id;
    let updated = source
        .supersede_uncommitted(old.quote_id, next)
        .expect("superseded");
    let accepted = source
        .confirm_quote(paid_request(&updated, "durable-key", &profile(), &processor_price()))
        .expect("accepted");
    let superseded = source
        .get_quote_revision(old.quote_id, 1)
        .cloned()
        .expect("superseded revision");
    let paid = OrderIntent {
        status: OrderStatus::Paid,
        ..accepted.order.clone()
    };

    let mut restarted = QuoteService::new();
    restarted.restore_quote(accepted.quote.clone());
    restarted.restore_quote(superseded);
    restarted.restore_order(paid.clone());
    restarted.restore_order(accepted.order.clone());
    assert_eq!(
        restarted.get_quote(old.quote_id).map(|q| q.quote_revision),
        Some(updated.quote_revision)
    );
    assert_eq!(
        restarted.get_quote_revision(old.quote_id, 1).map(|q| q.status),
        Some(QuoteStatus::Superseded)
    );
    assert_eq!(restarted.get_order(paid.order_id), Some(&paid));
    let retry = restarted
        .confirm_quote(paid_request(&updated, "durable-key", &profile(), &processor_price()))
        .expect("idempotent retry after restart");
    assert!(retry.existing);
    assert_eq!(retry.order.order_id, paid.order_id);
}

#[test]
#[ignore = "requires CLOUD_TEST_DATABASE_URL pointing to migrated PostgreSQL"]
fn durable_quote_and_order_authority_survives_restart() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    use diesel::{connection::SimpleConnection, prelude::*};

    let mut db = PgConnection::establish(&std::env::var("CLOUD_TEST_DATABASE_URL")?)?;
    db.batch_execute(
        "SET search_path TO pg_temp;
         CREATE TEMP TABLE cloud_quote_revisions
            (LIKE public.cloud_quote_revisions INCLUDING ALL);
         CREATE TEMP TABLE cloud_orders
            (LIKE public.cloud_orders INCLUDING ALL);",
    )?;

    let mut service = QuoteService::new();
    let q = service
        .create_quote(quote("3.99", "shared", 0, 399))
        .expect("quote");
    persist_quote_revision(&mut db, &q)?;
    assert_eq!(load_quote_history(&mut db, q.quote_id)?, vec![q.clone()]);
    assert_eq!(load_quote_revision(&mut db, q.quote_id, 1)?, Some(q.clone()));

    let first = service
        .confirm_quote(paid_request(&q, "db-idem-1", &profile(), &processor_price()))
        .expect("confirmation");
    persist_confirmation(&mut db, &first.quote, &first.order)?;
    assert_eq!(load_quote_revision(&mut db, q.quote_id, 1)?, Some(first.quote.clone()));

    // Simulate a fresh process: no in-memory quote/order state.
    let mut restarted = QuoteService::new();
    let revisions = load_quote_history(&mut db, q.quote_id)?;
    assert_eq!(revisions.last().map(|q| q.status), Some(QuoteStatus::Accepted));
    let stored_order = load_order_by_idempotency_key(&mut db, "db-idem-1")?
        .ok_or("order missing after reload")?;
    assert_eq!(stored_order.order_id, first.order.order_id);
    for revision in revisions {
        restarted.restore_quote(revision);
    }
    restarted.restore_order(stored_order);
    let retry = restarted
        .confirm_quote(paid_request(&q, "db-idem-1", &profile(), &processor_price()))
        .expect("durable retry");
    assert!(retry.existing);
    assert_eq!(retry.order.order_id, first.order.order_id);

    // Accepted revision remains immutable even if an older caller re-persists it.
    let mut tampered = first.quote.clone();
    tampered.status = QuoteStatus::Accepted;
    tampered.idempotency_key = Some("other".into());
    persist_quote_revision(&mut db, &tampered)?;
    assert_eq!(
        load_quote_revision(&mut db, q.quote_id, 1)?.and_then(|q| q.idempotency_key),
        Some("db-idem-1".to_string())
    );

    // Invoice and processor session bindings update the durable order, and
    // verified settlement marks it paid without allowing later downgrade.
    let invoice_id = Uuid::new_v4();
    let bound = restarted
        .attach_invoice(InvoiceAttach {
            order_id: first.order.order_id,
            invoice_id,
            issuer_branch_id: seller(),
            customer_branch_id: account(),
            customer_org_id: Uuid::from_bytes([10; 16]),
            offer_id: first.order.offer_id,
            offer_revision: first.order.offer_revision,
            currency: &first.quote.currency,
            total_minor: first.order.total_minor,
            amount_due_minor: first.order.due_now_minor,
        })
        .expect("invoice bound");
    persist_order(&mut db, &bound)?;
    let with_session = restarted
        .bind_payment_session(
            first.order.order_id,
            seller(),
            "acct_a",
            SettlementEnvironment::Test,
            "cs_durable",
        )
        .expect("session bound");
    persist_order(&mut db, &with_session)?;
    assert_eq!(
        load_order(&mut db, first.order.order_id)?.map(|o| o.processor_session_id),
        Some(Some("cs_durable".to_string()))
    );
    assert_eq!(
        persist_order_paid(&mut db, q.quote_id, invoice_id, "cs_durable")?,
        1
    );
    let paid = load_order(&mut db, first.order.order_id)?.ok_or("paid order missing")?;
    assert_eq!(paid.status, OrderStatus::Paid);
    persist_order(&mut db, &with_session)?;
    assert_eq!(
        load_order(&mut db, first.order.order_id)?.map(|o| o.status),
        Some(OrderStatus::Paid)
    );
    Ok(())
}
