use super::*;
use crate::plans::{verify_offer_revision_payload, DurableUpgradeQuote, UpgradeRejection};
use crate::BillingPeriod;
use chrono::{Duration, TimeZone, Utc};
use serde_json::json;
use uuid::Uuid;

fn now() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 23, 12, 0, 0)
        .single()
        .expect("timestamp")
}

fn quote(seller: Uuid, period: BillingPeriod, currency: &str, unit_minor: i64) -> DurableUpgradeQuote {
    let trial_days = match period {
        BillingPeriod::Yearly => 0,
        BillingPeriod::Monthly => 14,
    };
    DurableUpgradeQuote {
        quote_id: Uuid::from_bytes([21; 16]),
        quote_revision: 1,
        customer_account_branch_id: Uuid::from_bytes([1; 16]),
        customer_account_org_id: Uuid::from_bytes([10; 16]),
        seller_branch_id: seller,
        offer_id: Uuid::from_bytes([33; 16]),
        offer_revision: 2,
        offer_code: "standard-offer".to_string(),
        sku: "shared".to_string(),
        entitlement_plan: "shared".to_string(),
        term: period,
        quantity: 1,
        currency: currency.to_string(),
        unit_amount_minor: unit_minor,
        subtotal_minor: unit_minor,
        discount_minor: 0,
        tax_minor: 0,
        total_minor: unit_minor,
        due_now_minor: if trial_days > 0 { 0 } else { unit_minor },
        recurring_amount_minor: unit_minor,
        trial_days,
        terms_version: "2026-12".to_string(),
        status: "review".to_string(),
        issued_at: now(),
        valid_until: now() + Duration::minutes(30),
        accepted_at: None,
        idempotency_key: None,
    }
}

fn payload(seller: Uuid, period: &str, currency: &str, price: &str, trial_days: u32) -> serde_json::Value {
    let offer_key = Uuid::from_bytes([33; 16]).to_string();
    json!({
        "revisions": {
            (offer_key.clone()): [{
                "offer_id": offer_key,
                "seller_branch_id": seller.to_string(),
                "offer_code": "standard-offer",
                "revision": 2,
                "sku": "shared",
                "entitlement_plan": "shared",
                "period": period,
                "currency": currency,
                "unit_price": price,
                "trial": { "days": trial_days, "requires_payment_method": false },
                "product_active": true,
                "price_list_active": true,
                "effective_from": (now() - Duration::days(1)).to_rfc3339(),
                "effective_until": (now() + Duration::days(30)).to_rfc3339(),
                "price_list_valid_from": (now() - Duration::days(1)).date_naive().to_string(),
                "price_list_valid_until": (now() + Duration::days(30)).date_naive().to_string(),
            }]
        }
    })
}

#[test]
fn published_offer_revision_must_match_seller_plan_sku_term_currency_and_price() {
    let seller_a = Uuid::from_bytes([2; 16]);
    let seller_b = Uuid::from_bytes([3; 16]);
    let monthly = quote(seller_a, BillingPeriod::Monthly, "USD", 399);
    assert!(verify_offer_revision_payload(
        &payload(seller_a, "monthly", "USD", "3.99", 14),
        &monthly
    )
    .is_ok());

    // Two sellers publish different monthly/annual prices. A quote from one
    // seller's revision never validates against the other seller.
    let annual = quote(seller_b, BillingPeriod::Yearly, "EUR", 3990);
    assert!(verify_offer_revision_payload(
        &payload(seller_b, "yearly", "EUR", "39.90", 0),
        &annual
    )
    .is_ok());
    assert!(verify_offer_revision_payload(
        &payload(seller_a, "monthly", "USD", "3.99", 14),
        &annual
    )
    .is_err());
    assert_eq!(
        verify_offer_revision_payload(
            &payload(seller_a, "monthly", "USD", "4.99", 14),
            &monthly
        ),
        Err(UpgradeRejection::QuoteMismatch)
    );
    assert!(matches!(
        verify_offer_revision_payload(
            &payload(seller_a, "yearly", "USD", "3.99", 14),
            &monthly
        ),
        Err(UpgradeRejection::PriceNotPublished { .. })
    ));
    assert!(matches!(
        verify_offer_revision_payload(
            &payload(seller_a, "monthly", "EUR", "3.99", 14),
            &monthly
        ),
        Err(UpgradeRejection::PriceNotPublished { .. })
    ));
}

#[test]
fn quote_without_matching_published_revision_or_money_consistency_is_rejected() {
    let seller = Uuid::from_bytes([2; 16]);
    let monthly = quote(seller, BillingPeriod::Monthly, "USD", 399);
    let offer_key = Uuid::from_bytes([33; 16]).to_string();
    let mut wrong_revision = payload(seller, "monthly", "USD", "3.99", 14);
    wrong_revision["revisions"][offer_key.as_str()][0]["revision"] = json!(3);
    assert_eq!(
        verify_offer_revision_payload(&wrong_revision, &monthly),
        Err(UpgradeRejection::QuoteMismatch)
    );
    let mut inactive = payload(seller, "monthly", "USD", "3.99", 14);
    inactive["revisions"][offer_key.as_str()][0]["product_active"] = json!(false);
    assert!(matches!(
        verify_offer_revision_payload(&inactive, &monthly),
        Err(UpgradeRejection::PriceNotPublished { .. })
    ));
    let mut expired_offer = payload(seller, "monthly", "USD", "3.99", 14);
    expired_offer["revisions"][offer_key.as_str()][0]["effective_until"] =
        json!((now() - Duration::days(1)).to_rfc3339());
    assert!(matches!(
        verify_offer_revision_payload(&expired_offer, &monthly),
        Err(UpgradeRejection::PriceNotPublished { .. })
    ));

    let mut inconsistent = monthly.clone();
    inconsistent.total_minor = 399;
    inconsistent.subtotal_minor = 399;
    inconsistent.discount_minor = 50;
    inconsistent.tax_minor = 0;
    assert_eq!(
        inconsistent.to_server_quote(),
        Err(UpgradeRejection::QuoteMismatch)
    );
    let mut negative = monthly;
    negative.unit_amount_minor = -1;
    assert_eq!(
        negative.to_server_quote(),
        Err(UpgradeRejection::QuoteMismatch)
    );
}

#[test]
fn migration_owns_durable_quotes_evidence_and_branch_scoped_receipts() {
    let up = include_str!(
        "../../../../migrations/7.2.6-billing-standard-upgrade/up.sql"
    );
    let down = include_str!(
        "../../../../migrations/7.2.6-billing-standard-upgrade/down.sql"
    );
    for needle in [
        "CREATE TABLE IF NOT EXISTS billing_subscription_quotes",
        "seller_branch_id UUID NOT NULL",
        "offer_revision BIGINT NOT NULL",
        "valid_until TIMESTAMPTZ NOT NULL",
        "CONSTRAINT ck_subscription_quote_total",
        "CREATE TABLE IF NOT EXISTS billing_subscription_quote_evidence",
        "kind IN ('trial_voucher', 'settlement_confirmed', 'settlement_declined')",
        "UNIQUE (quote_id, kind, reference)",
        "CREATE TABLE IF NOT EXISTS billing_subscription_upgrade_receipts",
        "PRIMARY KEY (branch_id, idempotency_key)",
        "outcome IN ('applied', 'already_standard')",
    ] {
        assert!(up.contains(needle), "migration must contain {needle}");
    }
    for table in [
        "billing_subscription_upgrade_receipts",
        "billing_subscription_quote_evidence",
        "billing_subscription_quotes",
    ] {
        assert!(
            down.contains(&format!("DROP TABLE IF EXISTS {table}")),
            "down migration must drop {table}"
        );
    }
}
